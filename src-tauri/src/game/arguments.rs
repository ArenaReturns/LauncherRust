use super::manifest::destination;
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, fs, path::Path};

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Boolean,
    Number,
    String,
}

#[derive(Deserialize, Serialize)]
struct OptionField {
    key: String,
    description: String,
    #[serde(rename = "type")]
    kind: Kind,
    #[serde(skip_deserializing)]
    value: Option<String>,
}

#[derive(Serialize)]
pub struct Arguments {
    options: Vec<OptionField>,
    custom: String,
}

pub fn read(root: &Path, args: &str) -> Result<Option<Arguments>> {
    let path = destination(root, "game/args")?;
    if !path.try_exists()? {
        return Ok(None);
    }
    let metadata = path.metadata()?;
    ensure!(
        metadata.is_file() && metadata.len() <= 256 * 1024,
        "Fichier game/args invalide"
    );
    let mut options: Vec<OptionField> = serde_json::from_slice(&fs::read(path)?)?;
    let mut seen = HashSet::new();
    for field in &options {
        ensure!(
            !field.key.is_empty()
                && field
                    .key
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"_.-".contains(&c))
                && seen.insert(&field.key),
            "Clé d’argument invalide ou dupliquée"
        );
    }
    if options.is_empty() {
        return Ok(None);
    }

    // Use the same quoting rules as java::command. Leave ambiguous input in the raw editor.
    let mut custom = Vec::new();
    for token in shell_words::split(args)? {
        let arg = token.trim_start_matches('-');
        let (key, value) = arg
            .split_once('=')
            .map_or((arg, None), |(k, v)| (k, Some(v)));
        let Some(field) = options.iter_mut().find(|field| field.key == key) else {
            custom.push(token);
            continue;
        };
        let valid = match field.kind {
            Kind::Boolean => matches!(value, None | Some("true" | "false")),
            Kind::Number => value.is_some_and(|v| v.parse::<f64>().is_ok_and(f64::is_finite)),
            Kind::String => value.is_some_and(|v| !v.is_empty() && !v.contains(['\n', '\r'])),
        };
        if !valid || field.value.is_some() {
            return Ok(None);
        }
        field.value = Some(value.unwrap_or("true").to_owned());
    }
    Ok(Some(Arguments {
        options,
        custom: shell_words::join(custom),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_installed_options_without_losing_custom_arguments() -> Result<()> {
        let root = tempfile::tempdir()?;
        let read_args = |args| read(root.path(), args);
        assert!(read_args("")?.is_none());
        fs::create_dir(root.path().join("game"))?;
        let path = root.path().join("game/args");
        fs::write(
            &path,
            r#"[
            {"key":"FLAG","type":"boolean","description":"Toggle"},
            {"key":"NAME","type":"string","description":"Label"},
            {"key":"TAB","type":"number","description":"Index"}
        ]"#,
        )?;
        let parsed = read_args(r#"-FLAG NAME="test = ok" TAB=0 EXTRA='a b' EXTRA=2"#)?.unwrap();
        assert_eq!(parsed.options[0].value.as_deref(), Some("true"));
        assert_eq!(parsed.options[1].value.as_deref(), Some("test = ok"));
        assert_eq!(parsed.options[2].value.as_deref(), Some("0"));
        assert_eq!(
            shell_words::split(&parsed.custom)?,
            ["EXTRA=a b", "EXTRA=2"]
        );
        assert!(read_args("TAB=abc")?.is_none());
        assert!(read_args("FLAG FLAG")?.is_none());
        fs::write(&path, "broken")?;
        assert!(read_args("").is_err());
        Ok(())
    }
}
