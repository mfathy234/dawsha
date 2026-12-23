//! Text encodings supported by the Files editor when reopening a file.

/// One encoding choice in the Files editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EncodingChoice {
    /// Stable id used by the editor.
    pub id: &'static str,
    /// Label shown in the encoding picker.
    pub label: &'static str,
}

/// The encodings the Files editor can reopen and save.
pub const CHOICES: &[EncodingChoice] = &[
    EncodingChoice {
        id: "utf8",
        label: "UTF-8",
    },
    EncodingChoice {
        id: "utf16le",
        label: "UTF-16 LE",
    },
    EncodingChoice {
        id: "utf16be",
        label: "UTF-16 BE",
    },
    EncodingChoice {
        id: "windows-1252",
        label: "Western (Windows 1252)",
    },
    EncodingChoice {
        id: "iso-8859-1",
        label: "Western (ISO 8859-1)",
    },
    EncodingChoice {
        id: "windows-1256",
        label: "Arabic (Windows 1256)",
    },
    EncodingChoice {
        id: "iso-8859-6",
        label: "Arabic (ISO 8859-6)",
    },
    EncodingChoice {
        id: "windows-1251",
        label: "Cyrillic (Windows 1251)",
    },
    EncodingChoice {
        id: "windows-1250",
        label: "Central European (Windows 1250)",
    },
    EncodingChoice {
        id: "gbk",
        label: "Chinese (GBK)",
    },
    EncodingChoice {
        id: "big5",
        label: "Chinese (Big5)",
    },
    EncodingChoice {
        id: "shift_jis",
        label: "Japanese (Shift JIS)",
    },
    EncodingChoice {
        id: "euc-kr",
        label: "Korean (EUC-KR)",
    },
];

/// Decodes bytes using a supported explicit encoding and normalizes line breaks for the editor.
pub fn decode(bytes: &[u8], id: &str) -> Result<String, String> {
    let text = match id {
        "utf8" | "utf8bom" => {
            std::str::from_utf8(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes))
                .map_err(|_| "That encoding cannot read this file.".to_string())?
                .to_string()
        }
        "utf16le" | "utf16be" => {
            let body = if id == "utf16le" {
                bytes.strip_prefix(&[0xff, 0xfe]).unwrap_or(bytes)
            } else {
                bytes.strip_prefix(&[0xfe, 0xff]).unwrap_or(bytes)
            };
            if !body.len().is_multiple_of(2) {
                return Err("That encoding cannot read this file.".to_string());
            }
            let (pairs, _) = body.as_chunks::<2>();
            let units = pairs
                .iter()
                .map(|[first, second]| {
                    if id == "utf16le" {
                        u16::from_le_bytes([*first, *second])
                    } else {
                        u16::from_be_bytes([*first, *second])
                    }
                })
                .collect::<Vec<_>>();
            String::from_utf16(&units)
                .map_err(|_| "That encoding cannot read this file.".to_string())?
        }
        _ => {
            let encoding = encoding_rs::Encoding::for_label(id.as_bytes())
                .ok_or_else(|| "That encoding is not supported.".to_string())?;
            let (decoded, had_errors) = encoding.decode_without_bom_handling(bytes);
            if had_errors {
                return Err("That encoding cannot read this file.".to_string());
            }
            decoded.into_owned()
        }
    };
    Ok(text)
}

/// Encodes editor text using a supported explicit encoding.
pub fn encode(text: &str, id: &str) -> Result<Vec<u8>, String> {
    encode_with_bom(text, id, id == "utf8bom")
}

/// Encodes editor text while preserving the document's original byte-order-mark state.
pub fn encode_with_bom(text: &str, id: &str, has_bom: bool) -> Result<Vec<u8>, String> {
    match id {
        "utf8" | "utf8bom" => {
            if id == "utf8bom" || has_bom {
                Ok([&[0xef, 0xbb, 0xbf][..], text.as_bytes()].concat())
            } else {
                Ok(text.as_bytes().to_vec())
            }
        }
        "utf16le" | "utf16be" => {
            let mut out = Vec::new();
            if has_bom {
                out.extend_from_slice(if id == "utf16le" {
                    &[0xff, 0xfe]
                } else {
                    &[0xfe, 0xff]
                });
            }
            for unit in text.encode_utf16() {
                let bytes = if id == "utf16le" {
                    unit.to_le_bytes()
                } else {
                    unit.to_be_bytes()
                };
                out.extend_from_slice(&bytes);
            }
            Ok(out)
        }
        _ => {
            let encoding = encoding_rs::Encoding::for_label(id.as_bytes())
                .ok_or_else(|| "That encoding is not supported.".to_string())?;
            let mut lost = Vec::new();
            for character in text.chars() {
                if !lost.contains(&character) && encoding.encode(&character.to_string()).2 {
                    lost.push(character);
                }
            }
            if !lost.is_empty() {
                let shown = lost.iter().take(8).collect::<String>();
                let more = if lost.len() > 8 { " and more" } else { "" };
                let label = CHOICES
                    .iter()
                    .find(|choice| choice.id == id)
                    .map_or(id, |choice| choice.label);
                return Err(format!("{shown}{more} cannot be written in {label}."));
            }
            let (encoded, _, had_errors) = encoding.encode(text);
            if had_errors {
                return Err("That text cannot be written in this encoding.".to_string());
            }
            Ok(encoded.into_owned())
        }
    }
}
