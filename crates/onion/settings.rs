//! settings.json 写回通道（方案 4：模型选择用户级持久化 + 通用设置面）。
//!
//! /model 切换后持久化用户级 model 目标（model + base_url + effort），启动时
//! 读回覆盖 env 缺省。写回失败仅 warn、不影响本会话：
//! 写回失败不阻塞 /model 切换，仅在启动读回时以 env/内建缺省兜底。
//!
//! 除 `model` 外，`sections` 承载**通用设置面**：任意命名分区的键值对，由
//! [`SettingsSchema`] 声明字段类型与敏感标记，写入前校验、读取时按 schema
//! 脱敏（[`SettingsFile::redacted`]）——宿主/前端可安全展示设置而不泄露密钥。
//!
//! 磁盘形态 `<root>/settings.json`：
//! ```json
//! {
//!   "model": { "model": "Qwen3.8-27B", "base_url": "...", "effort": null },
//!   "sections": { "web": { "provider": "tavily", "apiKey": "..." } }
//! }
//! ```

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// 设置字段类型（写入校验用）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldKind {
    /// 字符串。
    String,
    /// 布尔。
    Bool,
    /// 数字（整数或浮点）。
    Number,
    /// 字符串数组。
    StringArray,
}

impl FieldKind {
    /// 值是否符合该类型。
    pub fn accepts(self, value: &Value) -> bool {
        match self {
            Self::String => value.is_string(),
            Self::Bool => value.is_boolean(),
            Self::Number => value.is_number(),
            Self::StringArray => value
                .as_array()
                .is_some_and(|items| items.iter().all(Value::is_string)),
        }
    }

    /// 类型名（错误信息用）。
    pub fn label(self) -> &'static str {
        match self {
            Self::String => "string",
            Self::Bool => "boolean",
            Self::Number => "number",
            Self::StringArray => "string[]",
        }
    }
}

/// 一个设置字段的声明。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldSpec {
    /// 字段名（分区内的键）。
    pub name: &'static str,
    /// 类型。
    pub kind: FieldKind,
    /// 是否敏感（读取时脱敏为 `***`）。
    pub secret: bool,
    /// 一句话说明（前端表单提示用）。
    pub description: &'static str,
}

impl FieldSpec {
    /// 普通字段。
    pub const fn field(name: &'static str, kind: FieldKind, description: &'static str) -> Self {
        Self { name, kind, secret: false, description }
    }

    /// 敏感字段（读取时脱敏）。
    pub const fn secret(name: &'static str, kind: FieldKind, description: &'static str) -> Self {
        Self { name, kind, secret: true, description }
    }
}

/// 一个设置分区的 schema。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionSchema {
    /// 分区名。
    pub name: &'static str,
    /// 字段声明。
    pub fields: &'static [FieldSpec],
}

impl SectionSchema {
    /// 按名查字段声明。
    pub fn field(&self, name: &str) -> Option<&'static FieldSpec> {
        self.fields.iter().find(|field| field.name == name)
    }
}

/// 设置写入错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsError {
    /// 分区不在 schema 中。
    UnknownSection(String),
    /// 字段不在分区 schema 中。
    UnknownField { section: String, field: String },
    /// 字段类型不符。
    TypeMismatch { field: String, expected: &'static str },
}

impl std::fmt::Display for SettingsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownSection(section) => write!(f, "unknown settings section: {section}"),
            Self::UnknownField { section, field } => {
                write!(f, "unknown field {field} in settings section {section}")
            }
            Self::TypeMismatch { field, expected } => {
                write!(f, "settings field {field} must be {expected}")
            }
        }
    }
}

impl std::error::Error for SettingsError {}

/// settings.json 磁盘形态。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsFile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<PersistedModelTarget>,
    /// 通用设置分区（分区名 → 键值对）。未在 schema 中声明的分区原样保留，
    /// 便于宿主扩展而不必改内核。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sections: BTreeMap<String, BTreeMap<String, Value>>,
}

/// 持久化的模型目标（model + provider 路由 + 可选 effort）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersistedModelTarget {
    pub model: String,
    pub base_url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
}

impl SettingsFile {
    /// 读取 `<root>/settings.json`；文件不存在 / 解析失败 → 缺省空表（不阻塞启动）。
    pub fn load(root: &Path) -> Self {
        let path = crate::paths::settings_file(root);
        match std::fs::read_to_string(&path) {
            Ok(content) => serde_json::from_str(&content).unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }

    /// 读取持久化的模型目标（None = 无写回记录，调用方回退 env/内建）。
    pub fn model_target(&self) -> Option<PersistedModelTarget> {
        self.model.clone()
    }

    /// 写回模型目标（model + base_url + effort）。写失败仅返回 Err，调用方
    /// 决定是否 warn（失败不影响本会话）。
    ///
    /// 保留既有 `sections`（只替换 `model` 分区），避免写模型时清掉其他设置。
    pub fn save_model_target(root: &Path, target: &PersistedModelTarget) -> std::io::Result<()> {
        let mut file = SettingsFile::load(root);
        file.model = Some(target.clone());
        file.save(root)
    }

    /// 读取一个设置分区的键值对（不存在返回空表）。
    pub fn section(&self, name: &str) -> Option<&BTreeMap<String, Value>> {
        self.sections.get(name)
    }

    /// 按 schema 校验并写入一个字段（读-改-写，保留其他分区）。
    ///
    /// 校验：分区须在 schema 中、字段须在分区 schema 中、值类型须匹配。
    /// 敏感字段照常落盘（磁盘是权威），仅在 [`Self::redacted`] 读取面脱敏。
    pub fn set_field(
        root: &Path,
        schema: &SectionSchema,
        field: &str,
        value: Value,
    ) -> Result<(), SettingsError> {
        let spec = schema
            .field(field)
            .ok_or_else(|| SettingsError::UnknownField {
                section: schema.name.to_string(),
                field: field.to_string(),
            })?;
        if !spec.kind.accepts(&value) {
            return Err(SettingsError::TypeMismatch {
                field: field.to_string(),
                expected: spec.kind.label(),
            });
        }
        let mut file = SettingsFile::load(root);
        file.sections
            .entry(schema.name.to_string())
            .or_default()
            .insert(field.to_string(), value);
        file.save(root).map_err(|error| SettingsError::TypeMismatch {
            field: format!("{field} (write failed: {error})"),
            expected: spec.kind.label(),
        })
    }

    /// 按 schema 脱敏后的副本（敏感字段值替换为 `***`）。
    ///
    /// 未在 schema 中声明的分区原样返回（内核不猜测其敏感性）。
    pub fn redacted(&self, schemas: &[SectionSchema]) -> SettingsFile {
        let mut copy = self.clone();
        for schema in schemas {
            let Some(section) = copy.sections.get_mut(schema.name) else {
                continue;
            };
            for spec in schema.fields.iter().filter(|spec| spec.secret) {
                if let Some(value) = section.get_mut(spec.name) {
                    *value = Value::String("***".to_string());
                }
            }
        }
        copy
    }

    /// 落盘（原子性由调用方保证；此处直接写）。
    pub fn save(&self, root: &Path) -> std::io::Result<()> {
        let path = crate::paths::settings_file(root);
        let content = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, content)
    }
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;
