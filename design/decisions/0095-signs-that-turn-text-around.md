# 0095 — Signs That Turn Text Around

**Date:** 2026-12-25

**Status:** Decided.

## Context
Nine signs of Unicode turn the direction of the text after them around, or end that: U+202A to U+202E, and U+2066 to U+2069. An editor and a page with code obey them, and the compiler does not. So a comment or a text with some of them can look like code, and code can look like a comment (CVE-2021-42574, "Trojan Source"). Whoever looks at a package of a stranger before using it, as `[PKG-10]` wants, sees something else than what runs.

Others do this:

| Who | What |
|---|---|
| Rust | An error for these nine in comments and texts, which a package can turn off |
| GCC | A warning if one of them is not ended on its line; for all of them with an option |
| Unicode (UTS #55) | Editors should show each line of code so that this cannot happen; the three marks below should be allowed |

## Choice
- **These nine are an error anywhere in a source file:** in comments, documentation, texts of every form, and between them. Nothing turns it off. The message names the sign by its number and shows the escape.
- **In a text, the escape says the same,** `\u{202e}`, and a reader sees it. A program that needs such a sign, such as one that puts a name of unknown direction into a sentence, has it like this.
- **`Debug` writes them as escapes,** because its text of a `String` is code that makes the same value.
- **`asterion fmt` changes nothing in such a file.** It refuses it like every file with an error, so the sign does not disappear before somebody has seen it.

## What is not refused
- **The letters of languages that are written from right to left.** Hebrew, Arabic, and all others are fine in comments and texts, and need none of the nine: editors find the direction from the letters.
- **The marks U+200E, U+200F, and U+061C.** Each stands for one letter that nobody sees, and turns nothing after it around by more than such a letter does. People who write these languages use them to put a full stop or a bracket at the right side of a word, and Unicode recommends them in code for that. Between words of code they have no meaning, and are an error as every such sign is (`[LEX-23]`).
- **Other signs that nobody sees,** such as U+200B. They can hide that two texts differ, but not what is code and what is not. Names have only letters of English (`[LEX-07]`), so two names never look the same through them.
- **Ends of lines that the language does not know:** U+2028, U+2029, and a carriage return without a line feed. Some editors begin a new line there, so the end of a comment can look like code in them. This stays open until somebody shows an editor or a page for code in common use that does it without a word.

## What we did not choose
- **Only signs that are not ended,** as GCC does. The pairs that are ended on their line can still show the text between them in another order, and a rule that needs counting is hard to say in a message.
- **A warning.** Whoever reads the code of a stranger does not compile it first.
