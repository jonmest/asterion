//! The pages: one for each module, and one that lists them.

use std::fmt::Write;

use crate::modules::{self, Item, Member, Module};
use crate::names::Place;
use crate::search::{self, Found};
use crate::website::code;
use crate::website::markup;

const STYLE: &str = include_str!("style.css");
const SEARCH: &str = include_str!("search.js");

/// A file of the website.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    /// Where it is, such as `std/core/list.html`.
    pub path: String,
    /// What is in it.
    pub content: String,
}

/// All files of the website about the modules. `title` is what it is about.
#[must_use]
pub fn pages(title: &str, modules: &[Module]) -> Vec<Page> {
    let mut pages = vec![
        Page {
            path: "index.html".to_owned(),
            content: index(title, modules),
        },
        Page {
            path: "style.css".to_owned(),
            content: STYLE.to_owned(),
        },
        Page {
            path: "search.js".to_owned(),
            content: format!("{}{SEARCH}", names(modules)),
        },
    ];
    pages.extend(modules.iter().map(|module| Page {
        path: path_of(module),
        content: about_module(title, modules, module),
    }));
    pages
}

/// The file of a module.
fn path_of(module: &Module) -> String {
    format!("{}.html", module.path)
}

/// The way from the page of a module back to the folder of the website.
fn root_from(module: &Module) -> String {
    "../".repeat(module.path.matches('/').count())
}

/// The address of something, from the folder of the website.
pub(super) fn address(found: &Found<'_>) -> String {
    let path = path_of(found.module());
    match found {
        Found::Module(_) => path,
        Found::Item(_, item) => format!("{path}#{}", item.name),
        Found::Member(_, item, member) => format!("{path}#{}.{}", item.name, member.name),
    }
}

/// Everything that can be searched for, as JavaScript.
fn names(modules: &[Module]) -> String {
    let mut out = String::from("const names = [\n");
    for found in search::everything(modules) {
        let mut summary = modules::summary(found.comment());
        if let Some(others) = modules::also_known_as(found.other_names()) {
            summary = format!("{summary} {others}");
        }
        let parts = [found.name(), address(&found), summary].map(|part| quoted(&part));
        writeln!(out, "  [{}],", parts.join(", ")).ok();
    }
    out.push_str("];\n\n");
    out
}

/// A text of JavaScript.
fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for letter in text.chars() {
        match letter {
            '"' | '\\' => out.extend(['\\', letter]),
            letter if letter.is_control() => out.push(' '),
            letter => out.push(letter),
        }
    }
    out.push('"');
    out
}

/// A page with `content` in the middle. `root` is the way to the folder of the website.
fn page(title: &str, root: &str, navigation: &str, content: &str) -> String {
    let title = markup::escaped(title);
    format!(
        "<!DOCTYPE html>\n\
         <html lang=\"en\">\n\
         <head>\n\
         <meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <title>{title}</title>\n\
         <link rel=\"stylesheet\" href=\"{root}style.css\">\n\
         <script defer src=\"{root}search.js\"></script>\n\
         </head>\n\
         <body data-root=\"{root}\">\n\
         <nav>\n\
         <input type=\"search\" id=\"search\" placeholder=\"Search\" aria-label=\"Search\" \
         autocomplete=\"off\">\n\
         {navigation}</nav>\n\
         <main>\n\
         <ul id=\"found\" hidden></ul>\n\
         <div id=\"page\">\n{content}</div>\n\
         </main>\n\
         </body>\n\
         </html>\n"
    )
}

/// The links to all modules, with a heading for each package.
fn navigation(title: &str, modules: &[Module], root: &str, here: Option<&Module>) -> String {
    let title = markup::escaped(title);
    let mut out = format!("<p><a href=\"{root}index.html\">{title}</a></p>\n<ul>\n");
    for module in modules {
        let is_here = here.is_some_and(|here| here.path == module.path);
        let mark = if is_here {
            " aria-current=\"page\""
        } else {
            ""
        };
        let path = path_of(module);
        writeln!(
            out,
            "<li><a href=\"{root}{path}\"{mark}>{}</a></li>",
            module.path
        )
        .ok();
    }
    out.push_str("</ul>\n");
    out
}

/// The page that lists the modules.
fn index(title: &str, modules: &[Module]) -> String {
    let mut out = format!("<h1>{}</h1>\n<dl>\n", markup::escaped(title));
    for module in modules {
        let links = code::Links {
            modules,
            from: Place::of(module, None),
            root: "",
        };
        let summary = markup::line(&modules::summary(&module.about), &links);
        let (path, name) = (path_of(module), &module.path);
        writeln!(
            out,
            "<dt><a href=\"{path}\">{name}</a></dt><dd>{summary}</dd>"
        )
        .ok();
    }
    out.push_str("</dl>\n");
    page(title, "", &navigation(title, modules, "", None), &out)
}

/// The page of one module.
fn about_module(title: &str, modules: &[Module], module: &Module) -> String {
    let root = root_from(module);
    let links = code::Links {
        modules,
        from: Place::of(module, None),
        root: &root,
    };
    let mut out = format!("<h1>{}</h1>\n", module.path);
    if let Some(place) = &module.place {
        writeln!(
            out,
            "<p class=\"place\">{}</p>",
            markup::line(place, &links)
        )
        .ok();
    }
    out.push_str(&markup::blocks(&module.about, &links));
    out.push_str(&contents(module));
    // The operations of an effect are in its own section.
    let groups = module.sections().into_iter();
    let groups = groups.filter(|group| group.effect.is_none());
    for group in groups {
        let heading = markup::line(&group.heading, &links);
        writeln!(out, "<h2 class=\"group\">{heading}</h2>").ok();
        out.push_str(&markup::blocks(&group.text, &links));
        out.extend(
            group
                .items
                .iter()
                .map(|item| about_item(module, item, &links)),
        );
    }
    let inner = module.for_handlers();
    if !inner.is_empty() {
        out.push_str("<h2 class=\"group\">For a handler of your own</h2>\n");
        out.extend(inner.iter().map(|item| about_item(module, item, &links)));
    }
    let heading = format!("{} - {title}", module.path);
    let navigation = navigation(title, modules, &root, Some(module));
    page(&heading, &root, &navigation, &out)
}

/// The names of what is in a module, by the groups of an index or by kind.
fn contents(module: &Module) -> String {
    let mut out = String::new();
    for section in module.sections() {
        let links = section.items.iter();
        let links = links.map(|item| (item.name.clone(), &item.name));
        let operations = section.operations().filter_map(|member| {
            let effect = &section.effect?.name;
            Some((format!("{effect}.{}", member.name), &member.name))
        });
        let links = links.chain(operations);
        let links = links.map(|(to, name)| format!("<a href=\"#{to}\">{name}</a>"));
        let links: Vec<_> = links.collect();
        let heading = markup::escaped(&section.heading);
        writeln!(out, "<p><b>{heading}:</b> {}</p>", links.join(", ")).ok();
    }
    out
}

/// A declaration, with a heading that a link can lead to.
fn about_item(module: &Module, item: &Item, links: &code::Links<'_>) -> String {
    let links = &code::Links {
        from: Place::of(module, Some(item)),
        ..*links
    };
    let name = &item.name;
    let mut out = format!("<section id=\"{name}\">\n<h2><a href=\"#{name}\">{name}</a></h2>\n");
    out.push_str(&code::block(&item.code, links));
    out.push_str(&markup::blocks(&item.comment, links));
    if !item.traits.is_empty() {
        let names = item.traits.iter().map(|name| code::name(name, links));
        let names: Vec<_> = names.collect();
        writeln!(out, "<p><b>Traits:</b> {}</p>", names.join(", ")).ok();
    }
    for Member { name: member, .. } in &item.members {
        // The code above has their comments already.
        writeln!(out, "<span id=\"{name}.{member}\"></span>").ok();
    }
    out.push_str("</section>\n");
    out
}
