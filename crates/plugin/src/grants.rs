//! Network permission globs.

/// Whether `url` (http/https) has a host matched by one of `globs`.
///
/// The host is the one `url::Url` parses (userinfo, `\` and fragments as a
/// browser reads them); the port is ignored; a host ending in `.` matches nothing.
pub fn host_allowed(globs: &[String], url: &str) -> bool {
    let Ok(url) = url::Url::parse(url) else {
        return false;
    };
    if !matches!(url.scheme(), "http" | "https") {
        return false;
    }
    // An IP matches only a glob naming that exact address, never a wildcard.
    let ip: std::net::IpAddr = match url.host() {
        Some(url::Host::Domain(host)) => return domain_allowed(globs, host),
        Some(url::Host::Ipv4(ip)) => ip.into(),
        Some(url::Host::Ipv6(ip)) => ip.into(),
        None => return false,
    };
    globs.iter().any(|glob| glob.parse() == Ok(ip))
}

fn domain_allowed(globs: &[String], host: &str) -> bool {
    if host.ends_with('.') {
        return false;
    }
    let host: Vec<&str> = host.split('.').collect();
    globs.iter().any(|glob| {
        let glob: Vec<&str> = glob.split('.').collect();
        labels_match(&glob, &host)
    })
}

/// Whether `glob` is an acceptable network permission: dot-separated labels of
/// ASCII letters, digits and `-`, where a label may be `*` (one or more whole
/// labels) except in the last two.
pub fn glob_valid(glob: &str) -> bool {
    let labels: Vec<&str> = glob.split('.').collect();
    let fixed_tail = labels.len().saturating_sub(2);
    labels.iter().enumerate().all(|(i, label)| {
        if *label == "*" {
            i < fixed_tail
        } else {
            !label.is_empty()
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        }
    })
}

/// `*` matches one or more whole host labels; other labels match ignoring case.
fn labels_match(glob: &[&str], host: &[&str]) -> bool {
    match glob.split_first() {
        None => host.is_empty(),
        Some((&"*", rest)) => (1..=host.len()).any(|n| labels_match(rest, &host[n..])),
        Some((label, rest)) => match host.split_first() {
            Some((first, host_rest)) => {
                first.eq_ignore_ascii_case(label) && labels_match(rest, host_rest)
            }
            None => false,
        },
    }
}

#[cfg(test)]
mod tests;
