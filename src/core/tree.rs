use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;

pub type PersonId = Uuid;
pub type EventId = Uuid;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Default)]
pub enum Gender {
    Male,
    Female,
    #[default]
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PersonDisplayMode {
    #[default]
    NameOnly,
    NameAndPhoto,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Person {
    pub id: PersonId,
    pub name: String,
    #[serde(default)]
    pub gender: Gender,
    pub birth: Option<String>, // "YYYY-MM-DD" など
    pub memo: String,
    #[serde(default)]
    pub position: (f32, f32), // 手動配置の座標（左上）
    #[serde(default)]
    pub deceased: bool, // 死亡フラグ
    #[serde(default)]
    pub death: Option<String>, // 死亡年月日 "YYYY-MM-DD" など
    #[serde(default)]
    pub photo_path: Option<String>, // 写真ファイルのパス
    #[serde(default)]
    pub display_mode: PersonDisplayMode, // 表示モード
    #[serde(default = "default_photo_scale")]
    pub photo_scale: f32, // 写真の倍率（デフォルト: 1.0）
    #[serde(default = "default_parent_edge_bend_percent")]
    pub parent_edge_bend_percent: f32, // 親子エッジの曲折位置（親からの割合%）
}

fn default_photo_scale() -> f32 {
    1.0
}

fn default_parent_edge_bend_percent() -> f32 {
    50.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParentChild {
    pub parent: PersonId,
    pub child: PersonId,
    pub kind: String, // "biological" / "adoptive" 等、今は自由文字列
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Spouse {
    pub person1: PersonId,
    pub person2: PersonId,
    pub memo: String, // 結婚年月日などのメモ
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Family {
    pub id: Uuid,
    pub name: String,
    pub members: Vec<PersonId>,
    pub color: Option<(u8, u8, u8)>, // RGB色
}

fn default_event_color() -> (u8, u8, u8) {
    (255, 255, 200) // デフォルトの淡い黄色
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Event {
    pub id: EventId,
    pub name: String,
    pub date: Option<String>, // "YYYY-MM-DD" など
    pub description: String,
    #[serde(default)]
    pub position: (f32, f32), // 手動配置の座標(左上)
    #[serde(default = "default_event_color")]
    pub color: (u8, u8, u8), // RGB色
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Default)]
pub enum EventRelationType {
    #[default]
    Line, // 直線
    #[serde(alias = "Arrow")]
    ArrowToPerson, // イベント → 人物
    ArrowToEvent, // 人物 → イベント
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventRelation {
    pub event: EventId,
    pub person: PersonId,
    #[serde(default)]
    pub relation_type: EventRelationType,
    pub memo: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FamilyTree {
    pub persons: HashMap<PersonId, Person>,
    pub edges: Vec<ParentChild>,
    #[serde(default)]
    pub spouses: Vec<Spouse>,
    #[serde(default)]
    pub families: Vec<Family>,
    #[serde(default)]
    pub events: HashMap<EventId, Event>,
    #[serde(default)]
    pub event_relations: Vec<EventRelation>,
}
