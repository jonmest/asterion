//! The HTML of a page: the one that `asterion build` writes for a package without its own
//! (PKG-21), and the script that `asterion dev` adds to every page that it serves (PKG-22).

/// The page of a package without an `index.html`. `#app` is where a page of `std/web/page` draws
/// itself. The script has its path from the root, because a page has addresses such as `/notes/3` too.
const INDEX: &str = "<!doctype html>
<html lang=\"en\">
  <head>
    <meta charset=\"utf-8\" />
    <meta name=\"viewport\" content=\"width=device-width\" />
    <title>TITLE</title>
  </head>
  <body>
    <main id=\"app\"></main>
    <script type=\"module\" src=\"/main.js\"></script>
  </body>
</html>
";

/// The path that the script of `asterion dev` listens to.
pub(crate) const EVENTS: &str = "/.asterion/events";

/// Loads the page again after a good build, also one that came while nobody saw it, and shows the messages of a failed one over it, or the
/// panic that ended the program of the page (PRG-94). It is no module, so that it runs before the
/// program does.
const SCRIPT: &str = "<script>
// Added by `asterion dev`, and not in any file.
{
  const show = (text) => {
    let shown = document.getElementById(\"asterion-errors\");
    if (shown === null) {
      shown = document.createElement(\"pre\");
      shown.id = \"asterion-errors\";
      shown.style.cssText = \"position:fixed;inset:0;z-index:2147483647;margin:0;padding:1rem;\" +
        \"overflow:auto;background:#fff;color:#a00;font:14px/1.4 monospace;white-space:pre-wrap\";
      document.body.append(shown);
    }
    shown.textContent = text;
  };
  // A browser has six connections for all tabs together, so one that nobody sees gives its own back.
  let events, builds;
  const listen = () => {
    events?.close();
    if (document.visibilityState !== \"visible\") return;
    events = new EventSource(\"/.asterion/events?builds\");
    events.addEventListener(\"reload\", () => location.reload());
    events.addEventListener(\"errors\", (event) => show(event.data));
    events.addEventListener(\"builds\", ({ data }) => {
      if (builds !== undefined && builds !== data) location.reload();
      builds = data;
    });
  };
  document.addEventListener(\"visibilitychange\", listen);
  listen();
  addEventListener(\"asterion-ended\", (event) => {
    event.preventDefault();
    show(event.detail);
  });
}
</script>
";

/// The page of the program `name`, or of a program without a name.
pub(crate) fn index(name: Option<&str>) -> String {
    // A name of a package has only letters, digits, and `_`, so it needs no escaping (PKG-02).
    INDEX.replace("TITLE", name.unwrap_or("page"))
}

/// A page to start from for an app, whose service sends the files of the page with their paths from
/// its folder (PKG-30).
pub(crate) fn index_of_app() -> String {
    INDEX
        .replace("TITLE", "The title")
        .replace("\"/main.js\"", "\"/dist/main.js\"")
}

/// The page that a build made, for the root of the folder of its package, while `asterion dev` serves
/// that folder (PKG-22).
pub(crate) fn index_at_root(html: &str) -> String {
    html.replace("src=\"/main.js\"", "src=\"/dist/main.js\"")
}

/// `html` with the script of `asterion dev` before its `</body>`, or at its end.
pub(crate) fn with_script(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let at = lower.rfind("</body>").unwrap_or(html.len());
    let (before, after) = html.split_at_checked(at).unwrap_or((html, ""));
    format!("{before}{SCRIPT}{after}")
}

/// A page for a path that has no file, which also shows the messages of a failed build.
pub(crate) fn not_found(path: &str) -> String {
    let path = path.replace('&', "&amp;").replace('<', "&lt;");
    with_script(&format!(
        "<!doctype html>\n<title>Not found</title>\n<p>There is no file for {path} here.</p>\n"
    ))
}

#[cfg(test)]
mod tests {
    use super::{EVENTS, SCRIPT, index, with_script};

    // [PKG-22]
    #[test]
    fn the_script_goes_before_the_end_of_the_body() {
        let page = with_script("<html><BODY><p>hi</p></BODY></html>");
        assert!(page.starts_with("<html><BODY><p>hi</p><script"), "{page}");
        assert!(page.ends_with("</script>\n</BODY></html>"), "{page}");
        assert!(with_script("<p>").starts_with("<p><script"));
        assert!(SCRIPT.contains(&format!("new EventSource(\"{EVENTS}?builds\")")));
    }

    // [PKG-21]
    #[test]
    fn the_page_is_named_after_the_program() {
        assert!(index(Some("hello")).contains("<title>hello</title>"));
        assert!(index(None).contains("src=\"/main.js\""));
    }
}
