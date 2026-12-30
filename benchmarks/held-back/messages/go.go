package main

import (
	"benchmarks/shared"
	"fmt"
	"maps"
	"slices"
	"strconv"
	"strings"
	"unicode/utf8"
)

type kind int

const (
	textKind kind = iota
	numberKind
	switchKind
	listKind
)

type rule struct {
	kind        kind
	least, most int64
}

type mistake struct {
	line, column int
	text         string
}

func (m mistake) Error() string { return m.text }

type setting struct {
	section, name string
	value         any // string, int64, bool, or []any
}

// Which settings there are, and what each one can be.
var known = map[string]rule{
	"server.port":     {numberKind, 1, 65535},
	"server.hosts":    {kind: listKind},
	"server.name":     {kind: textKind},
	"log.level":       {kind: textKind},
	"log.is_verbose":  {kind: switchKind},
	"cache.size":      {numberKind, 0, 1000000},
	"cache.is_shared": {kind: switchKind},
}

// Reading a value

type reader struct {
	line string
	at   int
}

func (r *reader) fail(at int, format string, values ...any) error {
	return mistake{column: at + 1, text: fmt.Sprintf(format, values...)}
}

func (r *reader) skipSpaces() {
	for r.at < len(r.line) && r.line[r.at] == ' ' {
		r.at++
	}
}

// The next sign, or 0 at the end.
func (r *reader) peek() byte {
	if r.at < len(r.line) {
		return r.line[r.at]
	}
	return 0
}

func (r *reader) word() string {
	length := strings.IndexAny(r.line[r.at:], " ,]#")
	if length < 0 {
		length = len(r.line) - r.at
	}
	return r.line[r.at : r.at+length]
}

func (r *reader) value() (any, error) {
	r.skipSpaces()
	switch sign := r.peek(); {
	case sign == 0:
		return nil, r.fail(r.at, "a value is missing")
	case sign == '"':
		return r.text()
	case sign == '[':
		r.at++
		return r.list()
	case sign >= '0' && sign <= '9' || sign == '-':
		word := r.word()
		number, err := strconv.ParseInt(word, 10, 64)
		if err != nil {
			return nil, r.fail(r.at, "`%s` is not a whole number", word)
		}
		r.at += len(word)
		return number, nil
	}
	word := r.word()
	if !slices.Contains([]string{"true", "yes", "false", "no"}, word) {
		return nil, r.fail(r.at, "`%s` is not a value: a text stands between `\"`", word)
	}
	r.at += len(word)
	return word == "true" || word == "yes", nil
}

func (r *reader) text() (any, error) {
	length := strings.IndexByte(r.line[r.at+1:], '"')
	if length < 0 {
		return nil, r.fail(r.at, "this text has no `\"` at its end")
	}
	text := r.line[r.at+1 : r.at+1+length]
	r.at += length + 2
	return text, nil
}

func (r *reader) list() (any, error) {
	values := []any{}
	for r.skipSpaces(); r.peek() != ']'; {
		value, err := r.value()
		if err != nil {
			return nil, err
		}
		values = append(values, value)
		r.skipSpaces()
		switch r.peek() {
		case ',':
			r.at++
			r.skipSpaces()
		case ']':
		default:
			return nil, r.fail(r.at, "a list goes on with `,` or ends with `]`")
		}
	}
	r.at++
	return values, nil
}

// Checking a setting

func (r rule) check(value any) string {
	switch r.kind {
	case textKind:
		if _, ok := value.(string); !ok {
			return "this has to be a text"
		}
	case switchKind:
		if _, ok := value.(bool); !ok {
			return "this has to be `true` or `false`"
		}
	case listKind:
		if _, ok := value.([]any); !ok {
			return "this has to be a list"
		}
	case numberKind:
		number, ok := value.(int64)
		if !ok {
			return "this has to be a number"
		}
		if number < r.least || number > r.most {
			return fmt.Sprintf("the number has to be from %d to %d", r.least, r.most)
		}
	}
	return ""
}

// How many letters have to be changed, added, or removed to make one word of the other.
func distance(one, other string) int {
	row := make([]int, len(other)+1)
	for i := range row {
		row[i] = i
	}
	for at := range len(one) {
		next := []int{at + 1}
		for place := range len(other) {
			changed := row[place]
			if one[at] != other[place] {
				changed++
			}
			next = append(next, min(changed, row[place+1]+1, next[place]+1))
		}
		row = next
	}
	return row[len(other)]
}

func probably(name string) string {
	names := slices.Sorted(maps.Keys(known))
	close := slices.MinFunc(names, func(a, b string) int { return distance(name, a) - distance(name, b) })
	if distance(name, close) <= 3 {
		return fmt.Sprintf(". Did you mean `%s`?", close)
	}
	return ""
}

func readSetting(section, line string) (setting, error) {
	r := &reader{line: line}
	left, _, ok := strings.Cut(line, "=")
	if !ok {
		return setting{}, r.fail(0, "a setting has the form `name = value`")
	}
	name := strings.TrimSpace(left)
	whole := section + "." + name
	rule, ok := known[whole]
	if !ok {
		return setting{}, r.fail(0, "there is no setting `%s`%s", whole, probably(whole))
	}
	r.at = len(left) + 1
	r.skipSpaces()
	start := r.at
	value, err := r.value()
	if err != nil {
		return setting{}, err
	}
	r.skipSpaces()
	if sign := r.peek(); sign != 0 && sign != '#' {
		return setting{}, r.fail(r.at, "nothing can follow the value")
	}
	if problem := rule.check(value); problem != "" {
		return setting{}, r.fail(start, "%s", problem)
	}
	return setting{section, name, value}, nil
}

func read(text string) (settings []setting, mistakes []mistake) {
	section := ""
	for at, line := range strings.Split(text, "\n") {
		trimmed := strings.TrimSpace(line)
		if trimmed == "" || trimmed[0] == '#' {
			continue
		}
		if trimmed[0] == '[' && strings.HasSuffix(trimmed, "]") {
			section = trimmed[1 : len(trimmed)-1]
			continue
		}
		s, err := readSetting(section, line)
		if err != nil {
			m := err.(mistake)
			m.line = at + 1
			mistakes = append(mistakes, m)
			continue
		}
		settings = append(settings, s)
	}
	return settings, mistakes
}

// The mistake below its line, with a mark at the place.
func (m mistake) shown(lines []string) string {
	number := strconv.Itoa(m.line)
	return fmt.Sprintf("error: %s\n%s | %s\n%s | %*s", m.text, number, lines[m.line-1],
		strings.Repeat(" ", utf8.RuneCountInString(number)), m.column, "^")
}

func part(number int64) string {
	port, level, shared, hosts := 8000+number%100, `"warn"`, "is_shared", `["a.example.com", "b"]`
	if number%11 == 0 {
		port = 70000
	}
	if number%7 == 0 {
		level = "warn"
	}
	if number%13 == 0 {
		shared = "is_shraed"
	}
	if number%17 == 0 {
		hosts = `["a.example.com" "b"]`
	}
	return fmt.Sprintf(`# Part %d
[server]
port = %d
hosts = %s   # two of them
name = "server %d"

[log]
level = %s
is_verbose = %t

[cache]
size = %d
%s = yes`, number, port, hosts, number, level, number%2 == 0, number*10, shared)
}

func main() {
	var parts []string
	for number := range int64(shared.Size()) {
		parts = append(parts, part(number))
	}
	text := strings.Join(parts, "\n")
	shared.Run(func() string {
		settings, mistakes := read(text)
		lines := strings.Split(text, "\n")
		var messages []string
		columns := 0
		for _, m := range mistakes {
			messages = append(messages, m.shown(lines))
			columns += m.column
		}
		return fmt.Sprintf("%d/%d/%d/%d", len(settings), len(messages), columns, len(strings.Join(messages, "\n")))
	})
}
