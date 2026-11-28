//! Explorer and timeline models cached independently of canvas pointer updates.
use super::{
    AppController, PersonRowVm, TimelineEventMarker, TimelineRow, TimelineTick,
    timeline::{EndpointKind, ProbeStatus, TimelineRange, probe_status, project_person},
};
use crate::{
    application::DocumentRepository,
    core::i18n::Language,
    domain::{
        Event, Person,
        date::{Calendar, DatePrecision, DateQualifier, DateValue, HistoricalDate},
        layout::generation::assign_generations,
    },
};
use slint::{Model, SharedString, VecModel, Weak};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

type CacheKey = (u64, Language, String, i32, i32, TimelineRange);
pub(super) struct WorkbenchState {
    query: String,
    generation: i32,
    sort: i32,
    range: TimelineRange,
    probe: i32,
    cached: Option<CacheKey>,
    cached_events: Option<(u64, Language, TimelineRange)>,
    builds: usize,
    people: Rc<VecModel<PersonRowVm>>,
    rows: Rc<VecModel<TimelineRow>>,
    ticks: Rc<VecModel<TimelineTick>>,
    event_markers: Rc<VecModel<TimelineEventMarker>>,
    event_details: BTreeMap<i32, SharedString>,
}
impl Default for WorkbenchState {
    fn default() -> Self {
        Self {
            query: String::new(),
            generation: 0,
            sort: 0,
            range: TimelineRange::new(1900, 2030).unwrap(),
            probe: 1980,
            cached: None,
            cached_events: None,
            builds: 0,
            people: Default::default(),
            rows: Default::default(),
            ticks: Default::default(),
            event_markers: Default::default(),
            event_details: BTreeMap::new(),
        }
    }
}
fn normalized(value: &str) -> String {
    value
        .chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect()
}
fn text(language: Language, ja: &str, en: &str) -> String {
    if language == Language::Japanese {
        ja.into()
    } else {
        en.into()
    }
}
fn year_label(year: i32, language: Language) -> String {
    if year <= 0 {
        let year = 1 - i64::from(year);
        if language == Language::Japanese {
            format!("前{year}")
        } else {
            format!("{year} BCE")
        }
    } else {
        year.to_string()
    }
}
pub(super) fn date_label(date: Option<HistoricalDate>, language: Language) -> String {
    let Some(date) = date else {
        return text(language, "不詳", "Unknown");
    };
    let Some(start) = date.start else {
        return text(language, "不詳", "Unknown");
    };
    let year = year_label(start.year, language);
    match date.qualifier {
        DateQualifier::Exact => year,
        DateQualifier::About => {
            if language == Language::Japanese {
                format!("{year}頃")
            } else {
                format!("c. {year}")
            }
        }
        DateQualifier::Before => format!("< {year}"),
        DateQualifier::After => format!("> {year}"),
        DateQualifier::Range => format!(
            "{year}–{}",
            date.end
                .map(|d| year_label(d.year, language))
                .unwrap_or_default()
        ),
    }
}
fn details(person: &Person, probe: i32, language: Language) -> String {
    let birth = date_label(person.birth, language);
    let death = date_label(person.death, language);
    let confirmed = person
        .alive_confirmed_year
        .map(|y| year_label(y, language))
        .unwrap_or_default();
    let status = match probe_status(person, probe) {
        ProbeStatus::Inside => text(
            language,
            "記載された年での生存区間に含まれます",
            "Within the lifespan in the recorded years",
        ),
        ProbeStatus::Outside => text(language, "生存する区間の外です", "Outside the lifespan"),
        ProbeStatus::Unknown => text(
            language,
            "入力情報だけでは生存を判定できません",
            "Insufficient evidence to determine survival",
        ),
        ProbeStatus::Invalid => text(
            language,
            "日付・原表記を確認してください",
            "Review dates and original source text",
        ),
    };
    let mut result = if language == Language::Japanese {
        format!(
            "出生：{birth} / 死亡：{death} / 存命確認：{confirmed}\n{}年：{status}",
            year_label(probe, language)
        )
    } else {
        format!(
            "Birth: {birth} / Death: {death} / Alive confirmed: {confirmed}\n{}: {status}",
            year_label(probe, language)
        )
    };
    // Keep source calendar/precision and raw values visible without interpreting them as Gregorian.
    for (label, date, raw) in [
        (
            text(language, "出生", "Birth"),
            person.birth,
            &person.legacy_birth_date_raw,
        ),
        (
            text(language, "死亡", "Death"),
            person.death,
            &person.legacy_death_date_raw,
        ),
    ] {
        if let Some(raw) = raw {
            result.push_str(&format!("\n{label}: {raw}"));
        }
        if let Some(date) = date {
            let calendar = match date.calendar {
                Calendar::Unspecified => text(language, "暦未指定", "Calendar unspecified"),
                Calendar::ProlepticGregorian => text(language, "グレゴリオ暦", "Gregorian"),
                Calendar::Julian => text(language, "ユリウス暦", "Julian"),
            };
            let precision = match date.precision {
                DatePrecision::Year => text(language, "年単位", "Year precision"),
                DatePrecision::Month => text(language, "月単位", "Month precision"),
                DatePrecision::Day => text(language, "日単位", "Day precision"),
            };
            let value = |v: DateValue| {
                let mut s = year_label(v.year, language);
                if let Some(m) = v.month {
                    s.push_str(&format!("-{m:02}"))
                }
                if let Some(d) = v.day {
                    s.push_str(&format!("-{d:02}"))
                }
                s
            };
            result.push_str(&format!(
                "\n{label}: {calendar} / {precision} / {}{}",
                date.start.map(value).unwrap_or_default(),
                date.end
                    .map(|v| format!(" – {}", value(v)))
                    .unwrap_or_default()
            ));
        }
    }
    result.push_str(&text(language,"\n年軸は原資料の暦表記です。暦変換や厳密な年齢計算は行いません。","\nThe axis uses source calendar years, without calendar conversion or exact age calculation."));
    result
}
fn row(person: &Person, range: TimelineRange, language: Language) -> TimelineRow {
    let life = project_person(person, range);
    let birth = date_label(person.birth, language);
    let death = if life.alive {
        format!(
            "{} {}",
            person
                .alive_confirmed_year
                .map(|y| year_label(y, language))
                .unwrap_or_default(),
            text(language, "存命確認", "alive confirmed")
        )
    } else {
        date_label(person.death, language)
    };
    let symbol = |kind| match kind {
        EndpointKind::About => "◇",
        EndpointKind::Before => "‹",
        EndpointKind::After | EndpointKind::Alive => "›",
        EndpointKind::Unknown => "",
        _ => "│",
    };
    let unknown_birth = life.birth.kind == EndpointKind::Unknown;
    let unknown_death = life.death.kind == EndpointKind::Unknown;
    let note = if life.invalid {
        text(language, "⚠ 日付・原表記を確認", "⚠ Review dates / source")
    } else if unknown_birth && unknown_death {
        text(
            language,
            "生没年不詳 · 位置未確定",
            "Dates unknown · position undetermined",
        )
    } else if life.birth.position.is_none()
        && life.death.position.is_none()
        && life.possible.is_none()
    {
        text(language, "表示範囲外", "Outside displayed range")
    } else {
        String::new()
    };
    TimelineRow {
        id: person.id.to_string().into(),
        name: person.name.clone().into(),
        dates: format!("{birth} — {death}").into(),
        birth_label: birth.into(),
        death_label: death.into(),
        birth_position: life.birth.position.unwrap_or_default() as f32,
        death_position: life.death.position.unwrap_or_default() as f32,
        birth_visible: life.birth.position.is_some() && !life.invalid,
        death_visible: life.death.position.is_some() && !life.invalid,
        birth_symbol: symbol(life.birth.kind).into(),
        death_symbol: symbol(life.death.kind).into(),
        certain_start: life.certain.map_or(0.0, |i| i.start as f32),
        certain_width: life.certain.map_or(0.0, |i| (i.end - i.start) as f32),
        possible_start: life.possible.map_or(0.0, |i| i.start as f32),
        possible_width: life.possible.map_or(0.0, |i| (i.end - i.start) as f32),
        birth_open: life.birth.open || unknown_birth,
        death_open: life.death.open || unknown_death,
        unknown_birth,
        unknown_death,
        alive: life.alive,
        invalid: life.invalid,
        clipped_left: life.clipped_left,
        clipped_right: life.clipped_right,
        note: note.into(),
    }
}

fn event_markers<'a>(
    events: impl IntoIterator<Item = &'a Event>,
    range: TimelineRange,
    language: Language,
) -> Vec<TimelineEventMarker> {
    let mut by_year = BTreeMap::new();
    for event in events {
        let Some(date) = event.occurred.filter(|date| date.validate().is_ok()) else {
            continue;
        };
        let Some(start) = date.start else {
            continue;
        };
        let Some(position) = range.visible_position(start.year) else {
            continue;
        };
        let (_, entries) = by_year
            .entry(start.year)
            .or_insert((position as f32, Vec::new()));
        let name = if event.name.trim().is_empty() {
            text(language, "名称未設定のイベント", "Unnamed event")
        } else {
            event.name.clone()
        };
        let label = match date.qualifier {
            DateQualifier::Exact => name.clone(),
            _ => format!("{name} ({})", date_label(Some(date), language)),
        };
        entries.push((start, name, event.id, label));
    }
    by_year
        .into_iter()
        .map(|(year, (position, mut entries))| {
            entries.sort_unstable();
            let mut details = year_label(year, language);
            for (_, _, _, label) in entries {
                details.push('\n');
                details.push_str(&label);
            }
            TimelineEventMarker {
                year,
                position,
                details: details.into(),
            }
        })
        .collect()
}

fn publish<T: Clone + PartialEq + 'static>(model: &VecModel<T>, rows: Vec<T>) {
    while model.row_count() > rows.len() {
        model.remove(model.row_count() - 1);
    }
    for (index, row) in rows.into_iter().enumerate() {
        if index == model.row_count() {
            model.push(row)
        } else if model.row_data(index).as_ref() != Some(&row) {
            model.set_row_data(index, row)
        }
    }
}
impl<R: DocumentRepository> AppController<R> {
    /// Number of complete explorer/timeline rebuilds, for performance diagnostics.
    pub fn workbench_builds(&self) -> usize {
        self.workbench_state.borrow().builds
    }
    pub(super) fn bind_workbench(&self, window: &super::MainWindow)
    where
        R: 'static,
    {
        let state = self.workbench_state.borrow();
        window.set_filtered_people(state.people.clone().into());
        window.set_timeline_rows(state.rows.clone().into());
        window.set_timeline_ticks(state.ticks.clone().into());
        window.set_timeline_event_markers(state.event_markers.clone().into());
        drop(state);
        let c = self.clone();
        window.on_workbench_view_requested(move |timeline| c.request_workbench_view(timeline));
        let c = self.clone();
        window.on_workbench_filter(move |query, generation, sort| {
            let mut state = c.workbench_state.borrow_mut();
            state.query = normalized(query.as_str());
            state.generation = generation.max(0);
            state.sort = sort.clamp(0, 2);
            drop(state);
            c.sync_workbench()
        });
        let c = self.clone();
        window.on_timeline_range_selected(move |start, end| {
            let range = start
                .trim()
                .parse::<i32>()
                .ok()
                .zip(end.trim().parse::<i32>().ok())
                .and_then(|(s, e)| TimelineRange::new(s, e));
            if let Some(window) = c.window.borrow().as_ref().and_then(Weak::upgrade) {
                window.set_timeline_range_error(range.is_none())
            }
            if let Some(range) = range {
                let mut state = c.workbench_state.borrow_mut();
                state.range = range;
                state.probe = state.probe.clamp(range.start, range.end);
                drop(state);
                c.sync_workbench()
            }
        });
        let c = self.clone();
        window.on_timeline_probe_selected(move |year| {
            let mut state = c.workbench_state.borrow_mut();
            state.probe = year.clamp(state.range.start, state.range.end);
            drop(state);
            c.sync_workbench()
        });
        let c = self.clone();
        window.on_timeline_probe_position_selected(move |position| {
            if !position.is_finite() {
                return;
            }
            let mut state = c.workbench_state.borrow_mut();
            state.probe = (f64::from(state.range.start)
                + (f64::from(state.range.end) - f64::from(state.range.start))
                    * f64::from(position.clamp(0.0, 1.0)))
            .round() as i32;
            drop(state);
            c.sync_workbench();
        });
        let c = self.clone();
        window.on_timeline_fit(move || {
            let session = c.session.borrow();
            let doc = session.document();
            let years: Vec<_> = doc
                .persons
                .values()
                .flat_map(|person| [person.birth, person.death])
                .chain(doc.events.values().map(|event| event.occurred))
                .flatten()
                .flat_map(|date| [date.start, date.end])
                .flatten()
                .map(|value| value.year)
                .chain(doc.persons.values().filter_map(|p| p.alive_confirmed_year))
                .collect();
            if let (Some(&lo), Some(&hi)) = (years.iter().min(), years.iter().max()) {
                let padding = ((i64::from(hi) - i64::from(lo)) / 20)
                    .max(5)
                    .min(i64::from(i32::MAX)) as i32;
                if let Some(range) =
                    TimelineRange::new(lo.saturating_sub(padding), hi.saturating_add(padding))
                {
                    let mut state = c.workbench_state.borrow_mut();
                    state.range = range;
                    state.probe = state.probe.clamp(range.start, range.end)
                }
            }
            drop(session);
            c.sync_workbench()
        });
        self.reset_workbench_view();
    }
    pub(super) fn reset_workbench_view(&self) {
        let mut state = self.workbench_state.borrow_mut();
        state.query.clear();
        state.generation = 0;
        state.sort = 0;
        state.range = TimelineRange::new(1900, 2030).unwrap();
        state.probe = 1980;
        state.cached = None;
        state.cached_events = None;
        drop(state);
        if let Some(window) = self.window.borrow().as_ref().and_then(Weak::upgrade) {
            window.set_people_query("".into());
            window.set_people_generation(0);
            window.set_people_sort(0);
            window.set_timeline_range_error(false);
            window.invoke_timeline_fit();
        }
    }
    pub(super) fn sync_workbench(&self) {
        let Some(window) = self.window.borrow().as_ref().and_then(Weak::upgrade) else {
            return;
        };
        let session = self.session.borrow();
        let doc = session.document();
        let language = self.settings.borrow().language;
        let mut state = self.workbench_state.borrow_mut();
        let event_key = (session.revision(), language, state.range);
        if state.cached_events != Some(event_key) {
            let markers = event_markers(doc.events.values(), state.range, language);
            state.event_details = markers
                .iter()
                .map(|marker| (marker.year, marker.details.clone()))
                .collect();
            publish(&state.event_markers, markers);
            state.cached_events = Some(event_key);
        }
        let key = (
            session.revision(),
            language,
            state.query.clone(),
            state.generation,
            state.sort,
            state.range,
        );
        if state.cached.as_ref() != Some(&key) {
            let generations = assign_generations(doc).unwrap_or_default();
            let mut people = doc
                .persons
                .values()
                .filter(|p| {
                    normalized(&p.name).contains(&state.query)
                        && (state.generation == 0
                            || generations
                                .get(&p.id)
                                .is_some_and(|g| *g + 1 == state.generation as usize))
                })
                .collect::<Vec<_>>();
            people.sort_by(|a, b| match state.sort {
                1 => normalized(&a.name)
                    .cmp(&normalized(&b.name))
                    .then(a.id.cmp(&b.id)),
                2 => generations
                    .get(&a.id)
                    .cmp(&generations.get(&b.id))
                    .then(a.id.cmp(&b.id)),
                _ => a
                    .birth
                    .and_then(|d| d.start)
                    .map(|v| i64::from(v.year))
                    .unwrap_or(i64::MAX)
                    .cmp(
                        &b.birth
                            .and_then(|d| d.start)
                            .map(|v| i64::from(v.year))
                            .unwrap_or(i64::MAX),
                    )
                    .then(a.id.cmp(&b.id)),
            });
            publish(
                &state.people,
                people
                    .iter()
                    .map(|p| PersonRowVm {
                        id: p.id.to_string().into(),
                        name: p.name.clone().into(),
                    })
                    .collect(),
            );
            publish(
                &state.rows,
                people
                    .iter()
                    .map(|p| row(p, state.range, language))
                    .collect(),
            );
            let mut ticks = vec![];
            for i in 0..=5 {
                let y = (i64::from(state.range.start)
                    + (i64::from(state.range.end) - i64::from(state.range.start)) * i / 5)
                    as i32;
                ticks.push(TimelineTick {
                    position: i as f32 / 5.0,
                    label: year_label(y, language).into(),
                })
            }
            publish(&state.ticks, ticks);
            let maximum = generations.values().copied().max().map_or(0, |g| g + 1);
            window.set_generation_labels(
                Rc::new(VecModel::from(
                    std::iter::once(text(language, "全世代", "All generations").into())
                        .chain((1..=maximum).map(|g| {
                            text(language, &format!("第{g}世代"), &format!("Generation {g}")).into()
                        }))
                        .collect::<Vec<slint::SharedString>>(),
                ))
                .into(),
            );
            state.cached = Some(key);
            state.builds += 1;
        }
        window.set_timeline_range_start(state.range.start.to_string().into());
        window.set_timeline_range_end(state.range.end.to_string().into());
        window.set_timeline_probe_year(state.probe);
        window.set_timeline_probe_label(year_label(state.probe, language).into());
        window.set_timeline_event_details(
            state
                .event_details
                .get(&state.probe)
                .cloned()
                .unwrap_or_default(),
        );
        window.set_timeline_probe_position(
            ((f64::from(state.probe) - f64::from(state.range.start))
                / (f64::from(state.range.end) - f64::from(state.range.start))) as f32,
        );
        let detail = self
            .selected_person()
            .and_then(|id| doc.persons.get(&id))
            .map(|p| details(p, state.probe, language))
            .unwrap_or_else(|| {
                text(
                    language,
                    "人物を選択してください。年の差は満年齢を意味しません。",
                    "Select a person. Differences between years are not exact ages.",
                )
            });
        window.set_timeline_details(detail.into());
    }
}

// AppController owns the state; this alias keeps the controller declaration small.
pub(super) type SharedWorkbench = Rc<RefCell<WorkbenchState>>;
