/// The addresses of the local model servers; an empty one means the server's usual address.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Addresses {
    pub lm_studio: String,
    pub ollama: String,
}

impl Addresses {
    pub(crate) fn of(&self, server: crate::Server) -> &str {
        match server {
            crate::Server::LmStudio => &self.lm_studio,
            crate::Server::Ollama => &self.ollama,
        }
    }
}

const NOT_HERE: &str = if cfg!(target_os = "macos") {
    "Use an address on this Mac, such as http://127.0.0.1:1234."
} else {
    "Use an address on this PC, such as http://127.0.0.1:1234."
};

/// `text` as `scheme://host[:port]` when it names this PC over http or https. Empty stays empty.
pub fn local_address(text: &str) -> Result<String, &'static str> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(String::new());
    }
    let (scheme, rest) = text.split_once("://").ok_or(NOT_HERE)?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return Err(NOT_HERE);
    }
    let rest = rest.strip_suffix('/').unwrap_or(rest).to_ascii_lowercase();
    let port = ["127.0.0.1", "localhost", "[::1]"]
        .iter()
        .find_map(|host| rest.strip_prefix(host))
        .ok_or(NOT_HERE)?;
    let port_is_valid = port.is_empty()
        || port.strip_prefix(':').is_some_and(|digits| {
            digits.bytes().all(|b| b.is_ascii_digit()) && digits.parse::<u16>().is_ok_and(|n| n > 0)
        });
    if !port_is_valid {
        return Err(NOT_HERE);
    }
    Ok(format!("{scheme}://{rest}"))
}

/// The address to call: the person's own, or the server's usual one.
pub(crate) fn resolve(server: crate::Server, text: &str) -> Result<String, &'static str> {
    let address = local_address(text)?;
    if !address.is_empty() {
        return Ok(address);
    }
    Ok(match server {
        crate::Server::LmStudio => "http://127.0.0.1:1234",
        crate::Server::Ollama => "http://127.0.0.1:11434",
    }
    .into())
}
