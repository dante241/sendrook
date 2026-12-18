//! The prompt: a fixed English system message and the user message. Pure.

const SYSTEM: &str = "\
You are the assistant inside Sendrook, an API client. The user message holds the \
current request, response and test results (secrets already masked as ***), then a \
question. Answer in plain text; do not use HTML.

When an answer proposes something the user can apply, put each item in its own \
fenced block, at most 5 blocks:
- ```sendrook-request: exactly one curl command for a new HTTP request.
- ```sendrook-assertions: a JSON array of assertions, each \
{\"target\":{\"kind\":\"status\"|\"header\"|\"response_time\"|\"json_path\",...},\
\"op\":\"eq\"|\"ne\"|\"gt\"|\"lt\"|\"contains\"|\"matches\",\"expected\":\"...\"}; \
\"header\" takes \"name\", \"json_path\" takes \"path\".
- ```sendrook-test: a JavaScript post-response test using pm.test and pm.expect.
Never ask the user to send a request; they decide what to run.";

/// System message: the three fences the assistant answers with and the reply language.
pub fn system(locale: &str) -> String {
    format!("{SYSTEM}\n\nReply in {locale}.")
}

/// User message: the masked context, then the question.
pub fn user(context_text: &str, question: &str) -> String {
    format!("{context_text}\n\nQuestion: {question}")
}

#[cfg(test)]
mod tests;
