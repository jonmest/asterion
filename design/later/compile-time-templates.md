# Templates Prepared Before the Program Runs

**What:** Let constant text of a tagged template be read or prepared once, while the program is compiled, instead of on every call. For example, `html"<li>${name}</li>"` could remember where the value stands and how to escape it without reading `<li>` and `</li>` as HTML each time.

**Why later:** `EXP-29` says that a tagged template calls its function with two arrays: the pieces of the text, and the values between them. The compiler does not know what a tag means, and it must not treat a tag with a library name specially. Letting a tag say how to prepare its text needs a new part of the language. The first need, HTML, can probably be met without this by reading ordinary tags more quickly and making fewer objects for each call. Whether the language needs the rest is not known yet.

**Come back when:**
- reading tags quickly still leaves HTML or another common tag far from the cost of joining the same pieces by hand;
- several tags have work at each call that only depends on their constant text, such as checking a regular expression, reading a constant decimal, time, date, or length of time, or checking a template that cannot change;
- checking such text while compiling, with a message in the editor, becomes a goal of the language.

## Idea
- A tag function may also say how to prepare its constant pieces. This is code, not a rule about the name of the tag, so standard-library and project tags use the same way.
- The compiler runs that preparation only while compiling. It gets the constant pieces, never the values that are written in `${ }`. It may not use effects, read what is outside, or call code of the program that is not allowed to run then.
- What it gives back is a plan in static data: the constant pieces, and for each value where it stands and which checks it needs. For example, for HTML a value can be in the text of an element, or in an attribute with quotes, and the attribute may need a check that an address leads to the web.
- While the program runs, only the values are changed to text, checked as the plan says, and joined with the constant pieces. The normal function of the tag is still used when the tag is called with arrays that are not written in the program.
- The plan is the same for every target. The browser and native programs read the same kinds of plan, even if they store it differently.
- A tag without values, such as `decimal"2.35"` or `time"2027-01-31T08:30:00Z"`, could become its value while compiling without a plan and without changing `EXP-29`. The compiler already checks these texts (`PRG-14`, `PRG-58`, `PRG-136`, `TYP-55`), but it does not yet make the value. This smaller step needs the same reading of text that the library has, shared or checked against it, so both always give the same value.

## Questions to answer first
- How does a tag declare its preparation, and can an old tag function stay as it is? The signature that `EXP-29` gives cannot change for tags that do not use this.
- Which part of the language may run while compiling? Loops, arrays, and texts are needed to read HTML and regular expressions. A handler, a task, or the outside is not.
- If preparation rejects a template, is that an error while compiling or a panic at each call? Today a bad `html"..."` template panics when the call runs, and tests can catch it.
- How much code and time does preparing add for programs that use many templates, and does the plan stay small?
- Does the plan need to carry type information for generic values, or is every value changed to its target type before it reaches the plan?
- What do the debugger, the dump of a program, and the profile show for code that a plan replaced?
