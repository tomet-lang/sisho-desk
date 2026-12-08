//! Markdown -> Tomet conversion, plus the App-facing `MigrationItem`
//! (a `tomet_indexer::workspace_scan::MigrationCandidate` decorated
//! with lazily-loaded content and UI/session state: `selected`,
//! `converted`). The index only ever knows about candidates (facts); this
//! module owns the mutable, per-session view of them.

use std::fs;
use std::path::PathBuf;

use tomet_config::PrinterConfig;
use tomet_indexer::workspace_scan::MigrationCandidate;
use tomet_printer::document_to_tmt_with_config;

#[derive(Debug, Clone)]
pub struct MigrationItem {
    pub source_path: PathBuf,
    pub target_path: PathBuf,
    pub markdown_src: String,
    pub tomet_src: String,
    pub selected: bool,
    pub converted: bool,
}

impl MigrationItem {
    pub fn from_candidate(candidate: MigrationCandidate) -> Self {
        Self {
            source_path: candidate.source_path,
            target_path: candidate.target_path,
            markdown_src: String::new(),
            tomet_src: String::new(),
            selected: false,
            converted: false,
        }
    }

    pub fn ensure_loaded(&mut self) {
        self.ensure_loaded_with_config(&PrinterConfig::default());
    }

    pub fn ensure_loaded_with_config(&mut self, config: &PrinterConfig) {
        if self.markdown_src.is_empty()
            && let Ok(src) = fs::read_to_string(&self.source_path)
        {
            let doc = tomet_convert_markdown::from_markdown(&src);
            let mut rendered = document_to_tmt_with_config(&doc, config);
            let has_id = doc.header.iter().any(|d| d.name.is_bare_named("id"));
            if !has_id
                && let Some(id_cfg) = config.meta.fields.get("id")
                && let Some(kind) = id_cfg.field_type.as_deref()
            {
                let generated = match kind {
                    "uuid" => {
                        let nanos = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_nanos();
                        Some(format!(
                            "{:08x}-{:04x}-4{:03x}-8{:03x}-{:012x}",
                            (nanos >> 96) as u32,
                            (nanos >> 80) as u16,
                            (nanos >> 64) as u16 & 0x0fff,
                            (nanos >> 48) as u16 & 0x0fff,
                            nanos as u64 & 0xffff_ffff_ffff
                        ))
                    }
                    "nanoid" => {
                        let nanos = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_nanos();
                        let raw = format!("{nanos:032x}");
                        let len = id_cfg.length.unwrap_or(8).min(raw.len());
                        Some(raw[..len].to_string())
                    }
                    _ => None,
                };
                if let Some(body) = generated {
                    let prefix = id_cfg.prefix.as_deref().unwrap_or_default();
                    let full_id = format!("{prefix}{body}");
                    rendered = format!("::id({full_id:?})\n{rendered}");
                }
            }
            self.tomet_src = rendered;
            self.markdown_src = src;
        }
    }
}

pub struct MigrationEngine;

impl MigrationEngine {
    /// Convert selected items and write `.tmt` files using specified printer config.
    pub fn execute_with_config(
        items: &mut [MigrationItem],
        remove_original: bool,
        config: &PrinterConfig,
    ) -> anyhow::Result<usize> {
        let mut count = 0;
        for item in items.iter_mut() {
            if !item.selected || item.converted {
                continue;
            }
            item.ensure_loaded_with_config(config);
            fs::write(&item.target_path, &item.tomet_src)?;
            item.converted = true;
            count += 1;
            if remove_original && item.source_path != item.target_path {
                let _ = fs::remove_file(&item.source_path);
            }
        }
        Ok(count)
    }

    /// Convert selected items and write `.tmt` files with default config.
    pub fn execute(items: &mut [MigrationItem], remove_original: bool) -> anyhow::Result<usize> {
        Self::execute_with_config(items, remove_original, &PrinterConfig::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tomet_indexer::workspace_scan::WorkspaceIndex;

    #[test]
    fn test_markdown_migration_conversion() {
        let dir_path = std::env::temp_dir().join(format!("tm_test_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir_path).unwrap();
        let md_path = dir_path.join("doc.md");
        fs::write(&md_path, "# Migration Test\n\n- item 1\n- item 2\n").unwrap();

        let index = WorkspaceIndex::build(&dir_path, &PrinterConfig::default(), &dir_path);
        let mut items: Vec<MigrationItem> = index
            .migration_candidates()
            .into_iter()
            .map(MigrationItem::from_candidate)
            .collect();
        assert_eq!(items.len(), 1);
        items[0].ensure_loaded();
        assert!(items[0].tomet_src.contains("=[Migration Test]"));
        assert!(!items[0].tomet_src.contains("@meta"));
        assert!(!items[0].tomet_src.contains("@id"));

        items[0].selected = true;
        let count = MigrationEngine::execute(&mut items, false).unwrap();
        assert_eq!(count, 1);
        assert!(dir_path.join("doc.tmt").exists());
        let _ = fs::remove_dir_all(&dir_path);
    }

    #[test]
    fn test_migration_with_id_config_outputs_modern_id_declaration() {
        let dir_path = std::env::temp_dir().join(format!("tm_test_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir_path).unwrap();
        let md_path = dir_path.join("doc.md");
        fs::write(&md_path, "# Note with ID\n\nContent.\n").unwrap();

        let cfg = tomet_config::load_config_from_str(
            r#"::field( id: ( type: nanoid, prefix: "doc-" ) )"#,
        )
        .unwrap();
        let index = WorkspaceIndex::build(&dir_path, &cfg, &dir_path);
        let mut items: Vec<MigrationItem> = index
            .migration_candidates()
            .into_iter()
            .map(MigrationItem::from_candidate)
            .collect();
        assert_eq!(items.len(), 1);
        items[0].ensure_loaded_with_config(&cfg);

        assert!(
            items[0].tomet_src.contains("::id("),
            "tomet_src must contain ::id: {}",
            items[0].tomet_src
        );
        assert!(
            !items[0].tomet_src.contains("@id"),
            "tomet_src must not contain @id: {}",
            items[0].tomet_src
        );
        assert!(
            !items[0].tomet_src.contains("@meta"),
            "tomet_src must not contain @meta: {}",
            items[0].tomet_src
        );

        let _ = fs::remove_dir_all(&dir_path);
    }
}
