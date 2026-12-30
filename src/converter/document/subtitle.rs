use anyhow::{Context, Result, bail};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
struct SubtitleCue {
    start_ms: String, // "HH:MM:SS.mmm" (dot separator)
    end_ms: String,   // "HH:MM:SS.mmm" + optional trailing cue settings
    lines: Vec<String>,
}

fn normalize_timestamp_to_vtt(ts: &str) -> Option<String> {
    let trimmed = ts.trim();
    let dot_norm = trimmed.replace(',', ".");
    let (hms, ms) = dot_norm.split_once('.')?;
    if !(1..=3).contains(&ms.len()) || !ms.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let ms_padded = format!("{:0<3}", ms);
    let parts: Vec<&str> = hms.split(':').collect();
    match parts.len() {
        2 if parts
            .iter()
            .all(|p| p.len() == 2 && p.chars().all(|c| c.is_ascii_digit())) =>
        {
            Some(format!("00:{}:{}.{}", parts[0], parts[1], ms_padded))
        }
        3 if !parts[0].is_empty()
            && parts[1].len() == 2
            && parts[2].len() == 2
            && parts.iter().all(|p| p.chars().all(|c| c.is_ascii_digit())) =>
        {
            Some(format!(
                "{:0>2}:{}:{}.{}",
                parts[0], parts[1], parts[2], ms_padded
            ))
        }
        _ => None,
    }
}

fn is_vtt_block_keyword(first_line: &str, keyword: &str) -> bool {
    first_line == keyword
        || first_line
            .strip_prefix(keyword)
            .is_some_and(|rest| rest.starts_with(char::is_whitespace))
}

fn parse_subtitle_cues(raw: &str) -> Vec<SubtitleCue> {
    let cleaned = raw
        .trim_start_matches('\u{FEFF}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let mut cues = Vec::new();

    let mut blocks: Vec<Vec<&str>> = Vec::new();
    let mut current: Vec<&str> = Vec::new();
    for line in cleaned.lines() {
        let trimmed_end = line.trim_end();
        if trimmed_end.trim().is_empty() {
            if !current.is_empty() {
                blocks.push(std::mem::take(&mut current));
            }
        } else {
            current.push(trimmed_end);
        }
    }
    if !current.is_empty() {
        blocks.push(current);
    }

    for lines in blocks {
        let first = lines[0].trim();
        if is_vtt_block_keyword(first, "WEBVTT")
            || is_vtt_block_keyword(first, "NOTE")
            || is_vtt_block_keyword(first, "STYLE")
            || is_vtt_block_keyword(first, "REGION")
        {
            continue;
        }

        let Some(ts_idx) = lines.iter().position(|l| l.contains("-->")) else {
            continue;
        };
        let ts_line = lines[ts_idx].trim();
        let Some((lhs, rhs_all)) = ts_line.split_once("-->") else {
            continue;
        };
        let Some(start_vtt) = normalize_timestamp_to_vtt(lhs) else {
            continue;
        };
        let rhs_trim = rhs_all.trim();
        let mut rhs_parts = rhs_trim.splitn(2, char::is_whitespace);
        let end_tok = rhs_parts.next().unwrap_or("");
        let Some(end_vtt) = normalize_timestamp_to_vtt(end_tok) else {
            continue;
        };
        let settings = rhs_parts.next().map(str::trim).filter(|s| !s.is_empty());
        let end_with_settings = match settings {
            Some(s) => format!("{} {}", end_vtt, s),
            None => end_vtt,
        };

        let text_lines: Vec<String> = lines[ts_idx + 1..].iter().map(|l| l.to_string()).collect();
        if !text_lines.is_empty() {
            cues.push(SubtitleCue {
                start_ms: start_vtt,
                end_ms: end_with_settings,
                lines: text_lines,
            });
        }
    }

    cues
}

pub(super) fn strip_subtitle_markup(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < line.len() {
        let rest = &line[i..];
        if let Some(after) = rest.strip_prefix('<') {
            if !after.starts_with(char::is_whitespace)
                && let Some(end) = after.find(['>', '<'])
                && after.as_bytes()[end] == b'>'
            {
                i += 1 + end + 1;
                continue;
            }
            out.push('<');
            i += 1;
        } else if let Some(after) = rest.strip_prefix('{') {
            if after.starts_with('\\')
                && let Some(end) = after.find(['}', '{'])
                && end > 1
                && after.as_bytes()[end] == b'}'
            {
                i += 1 + end + 1;
                continue;
            }
            out.push('{');
            i += 1;
        } else {
            let Some(ch) = rest.chars().next() else {
                break;
            };
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out.trim().to_string()
}

/// Converts `.srt` / `.vtt` subtitles purely in Rust to `.txt`, `.srt`, or `.vtt`.
pub fn convert_subtitle(
    input_path: &Path,
    target_format: &str,
    custom_output_dir: Option<&Path>,
) -> Result<PathBuf> {
    convert_subtitle_with_policy(
        input_path,
        target_format,
        custom_output_dir,
        crate::converter::OutputPolicy::default(),
    )
}

pub fn convert_subtitle_with_policy(
    input_path: &Path,
    target_format: &str,
    custom_output_dir: Option<&Path>,
    policy: crate::converter::OutputPolicy,
) -> Result<PathBuf> {
    let target = target_format.trim().to_ascii_lowercase();
    if !crate::converter::is_supported_subtitle_target(&target) {
        bail!(
            "{}: subtitle -> .{}",
            crate::i18n::t("err_unsupported_conversion"),
            target_format
        );
    }

    let raw = fs::read_to_string(input_path).with_context(|| {
        format!(
            "{}: {}",
            crate::i18n::t("err_subtitle_read"),
            input_path.display()
        )
    })?;
    let cues = parse_subtitle_cues(&raw);
    if cues.is_empty() {
        bail!(
            "{}: {}",
            crate::i18n::t("err_subtitle_no_cues"),
            input_path.display()
        );
    }

    let output_path = crate::converter::claim_output_path_with_policy(
        crate::converter::determine_output_path_with_policy(
            input_path,
            &target,
            custom_output_dir,
            policy,
        ),
        policy,
    )?;
    crate::converter::ensure_parent_dir(&output_path)?;

    let out_content = match target.as_str() {
        "txt" => {
            let mut paragraphs = Vec::new();
            for cue in &cues {
                let cleaned_lines: Vec<String> = cue
                    .lines
                    .iter()
                    .map(|l| strip_subtitle_markup(l))
                    .filter(|l| !l.is_empty())
                    .collect();
                if !cleaned_lines.is_empty() {
                    paragraphs.push(cleaned_lines.join("\n"));
                }
            }
            let mut joined = paragraphs.join("\n\n");
            if !joined.is_empty() {
                joined.push('\n');
            }
            joined
        }
        "srt" => {
            let mut blocks = Vec::with_capacity(cues.len());
            for (idx, cue) in cues.iter().enumerate() {
                let start_srt = cue.start_ms.replace('.', ",");
                let end_only = cue.end_ms.split_whitespace().next().unwrap_or(&cue.end_ms);
                let end_srt = end_only.replace('.', ",");
                blocks.push(format!(
                    "{}\n{} --> {}\n{}",
                    idx + 1,
                    start_srt,
                    end_srt,
                    cue.lines.join("\n")
                ));
            }
            let mut joined = blocks.join("\n\n");
            joined.push('\n');
            joined
        }
        "vtt" => {
            let mut blocks = Vec::with_capacity(cues.len());
            for cue in &cues {
                blocks.push(format!(
                    "{} --> {}\n{}",
                    cue.start_ms,
                    cue.end_ms,
                    cue.lines.join("\n")
                ));
            }
            format!("WEBVTT\n\n{}\n", blocks.join("\n\n"))
        }
        _ => unreachable!(),
    };

    let pending = crate::converter::PendingOutput::new(&output_path);
    fs::write(pending.path(), out_content)?;
    pending.commit_with_policy(policy)
}
