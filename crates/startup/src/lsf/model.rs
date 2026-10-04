//! Typed model of profile.lsf.
#[derive(Debug, Clone, PartialEq)]
pub struct StrRef {
    pub file: String,
    pub key: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ActionFlags {
    pub execute: bool,
    pub close: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Exec {
    pub path: String,
    pub workdir: String,
    pub arguments: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ImagesDef {
    pub normal: Option<String>,
    pub selected: Option<String>,
    pub pressed: Option<String>,
    pub disabled: Option<String>,
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SoundsDef {
    pub mouse_click: Option<String>,
    pub mouse_over: Option<String>,
}

/// `hotspot { disable = … }` — когда hotspot рисуется Disabled и не реагирует. Оригинал StartUp.exe
/// {ДИЗ}: парсер hotspot `sub_411170` принимает ключ `disable` рядом с `action`; парсер значения
/// `sub_40B950` берёт ТОЛЬКО `always`/`if_installed`/`if_not_installed` (иное — ANTLR NoViableAlt =
/// ошибка разбора) и кладёт int-режим в запись hotspot: `sub_407F00` always→3, `sub_407F80`
/// if_installed→1, `sub_408000` if_not_installed→2. `error` — НЕ значение disable: токен 25 — КЛЮЧ
/// exec-блока (`action = execute { path… error = strres{…} workdir… }`, `sub_40DC90` case 25).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DisableMode {
    /// No `disable` key (mode 0): the hotspot behaves normally.
    #[default]
    None,
    /// `disable = if_installed` (mode 1): disabled when the install probe says installed.
    IfInstalled,
    /// `disable = if_not_installed` (mode 2): disabled when NOT installed.
    IfNotInstalled,
    /// `disable = always` (mode 3): disabled unconditionally.
    Always,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HotspotDef {
    pub rect: (i32, i32, i32, i32),
    pub action: ActionFlags,
    pub exec: Option<Exec>,
    pub disable: DisableMode,
    pub images: ImagesDef,
    pub sounds: SoundsDef,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Background {
    pub image: String,
    pub sound: String,
    pub title: StrRef,
    pub region: Vec<(i32, i32)>,
}
#[derive(Debug, Clone, PartialEq)]
pub struct RegistryDef {
    pub install: String,
    pub error_message: Option<StrRef>,
}
#[derive(Debug, Clone, PartialEq)]
pub struct OptionsDef {
    pub registry: RegistryDef,
    pub no_run_if_present: Vec<StrRef>,
}
#[derive(Debug, Clone, PartialEq)]
pub struct AnimDef {
    pub delay: u64,
    pub origin: (i32, i32),
    pub images: Vec<String>,
}
#[derive(Debug, Clone, PartialEq)]
pub struct FontSpec {
    pub name: String,
    pub size: i64,
    pub rgb: u32,
}
#[derive(Debug, Clone, PartialEq)]
pub struct TipsDef {
    pub rect: (i32, i32, i32, i32),
    pub source: String,
    pub font: FontSpec,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    pub options: OptionsDef,
    pub background: Background,
    pub hotspots: Vec<HotspotDef>,
    pub animation: Option<AnimDef>,
    pub tips: Option<TipsDef>,
}
