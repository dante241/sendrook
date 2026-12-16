//! The prompt: a fixed English system message and the user message. Pure.

/// System message: the three fences the assistant answers with and the reply language.
pub fn system(locale: &str) -> String {
    todo!()
}

/// User message: the masked context, then the question.
pub fn user(context_text: &str, question: &str) -> String {
    todo!()
}
