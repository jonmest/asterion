# `static_site`

Makes a web site out of a folder: each `.md` file becomes a page in the frame of `layout.html`, and all other files are copied. With `--watch`, it makes the site again after each change.

```sh
asterion run examples/static_site -- examples/static_site/sample target/site
asterion run examples/static_site -- --watch examples/static_site/sample target/site
```

It knows headings (`#`), lists (`-`), and paragraphs. The tests use files in memory: `asterion test examples/static_site`.
