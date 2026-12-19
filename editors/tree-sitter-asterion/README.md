# tree-sitter-asterion

Tree-sitter grammar and queries for the Asterion programming language (`.ast`).

## Building and testing

Requires the [`tree-sitter` CLI](https://tree-sitter.github.io/tree-sitter/creating-parsers/1-getting-started.html):

```bash
cd editors/tree-sitter-asterion
tree-sitter generate
tree-sitter test
```

You can also parse every `.ast` file in the repository to verify coverage:

```bash
tree-sitter parse ../../stdlib/src/*.ast
```

## Neovim setup

1. Register the `.ast` filetype and the local parser in your Neovim config (`init.lua`):

```lua
vim.filetype.add({
  extension = {
    ast = "asterion",
  },
})

local parser_config = require("nvim-treesitter.parsers").get_parser_configs()
parser_config.asterion = {
  install_info = {
    url = "/path/to/asterion/editors/tree-sitter-asterion",
    files = { "src/parser.c", "src/scanner.c" },
  },
  filetype = "asterion",
}
```

2. Copy or symlink `queries/*.scm` into your Neovim runtime directory (`~/.config/nvim/queries/asterion/`):

```bash
mkdir -p ~/.config/nvim/queries
ln -s /path/to/asterion/editors/tree-sitter-asterion/queries ~/.config/nvim/queries/asterion
```

3. Run `:TSInstall asterion` in Neovim.

## Helix / Zed

- **Helix**: add an `[[language]]` entry for `asterion` with `file-types = ["ast"]` and point `[[grammar]]` at this directory, then run `hx --grammar fetch && hx --grammar build`.
- **Zed**: reference this grammar and `queries/` from a Zed language extension's `extension.toml` and `languages/asterion/config.toml`.
