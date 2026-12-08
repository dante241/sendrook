//! Requests as code snippets.

use sendrook_model::{ResolvedRequest, Snippet, SnippetLang};

mod csharp;
mod go;
mod httpie;
mod java;
mod js;
mod kotlin;
mod php;
mod python;
mod rust;
mod swift;
mod wget;

/// `req` as code in `lang`, without a trailing newline: where the text goes (stdout,
/// a file, the clipboard) decides how it ends.
pub fn render(lang: SnippetLang, req: &ResolvedRequest) -> Snippet {
    let mut snippet = match lang {
        SnippetLang::Curl => super::curl::render(req),
        SnippetLang::Httpie => httpie::render(req),
        SnippetLang::Wget => wget::render(req),
        SnippetLang::RustReqwest => rust::render(req),
        SnippetLang::JsFetch => js::render(req),
        SnippetLang::PythonRequests => python::render(req),
        SnippetLang::GoNethttp => go::render(req),
        SnippetLang::Php => php::render(req),
        SnippetLang::Java => java::render(req),
        SnippetLang::Csharp => csharp::render(req),
        SnippetLang::Swift => swift::render(req),
        SnippetLang::Kotlin => kotlin::render(req),
    };
    let len = snippet.text.trim_end_matches('\n').len();
    snippet.text.truncate(len);
    snippet
}
