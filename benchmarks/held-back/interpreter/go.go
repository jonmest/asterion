package main

import (
	"benchmarks/shared"
	"errors"
	"fmt"
	"slices"
	"strconv"
	"strings"
	"unicode"
)

type tokenKind int

const (
	end tokenKind = iota
	number
	word
	sign
)

type token struct {
	kind  tokenKind
	text  string
	value int64
}

type expression interface{}

type constant struct{ value int64 }
type variable struct{ name string }
type call struct {
	function  string
	arguments []expression
}
type calculation struct {
	operator    string
	left, right expression
}

type statement interface{}

type set struct {
	name  string
	value expression
}
type while struct {
	condition expression
	body      []statement
}
type branch struct {
	condition       expression
	then, otherwise []statement
}
type giveBack struct{ value expression }
type printOut struct{ value expression }

type function struct {
	parameters []string
	body       []statement
}

type program struct {
	functions  map[string]function
	statements []statement
}

// From the text to tokens

var signs = []string{"==", "<=", "(", ")", "{", "}", "+", "-", "*", "/", "%", "<", "=", ","}

func isPartOfWord(r rune) bool { return unicode.IsLetter(r) || unicode.IsDigit(r) || r == '_' }

func tokensOf(text string) ([]token, error) {
	var found []token
	for left := strings.TrimSpace(text); left != ""; left = strings.TrimSpace(left) {
		length := strings.IndexFunc(left, func(r rune) bool { return !isPartOfWord(r) })
		if length < 0 {
			length = len(left)
		}
		if length > 0 {
			t := token{kind: word, text: left[:length]}
			if value, err := strconv.ParseInt(t.text, 10, 64); err == nil {
				t.kind, t.value = number, value
			}
			found = append(found, t)
			left = left[length:]
			continue
		}
		at := slices.IndexFunc(signs, func(s string) bool { return strings.HasPrefix(left, s) })
		if at < 0 {
			return nil, fmt.Errorf("unknown sign %q", left[:1])
		}
		found = append(found, token{kind: sign, text: signs[at]})
		left = left[len(signs[at]):]
	}
	return found, nil
}

// From tokens to the tree

type parser struct {
	tokens []token
	at     int
}

func (p *parser) peek() token {
	if p.at < len(p.tokens) {
		return p.tokens[p.at]
	}
	return token{}
}

func (p *parser) next() token {
	t := p.peek()
	p.at++
	return t
}

func (p *parser) skip(kind tokenKind, text string) bool {
	t := p.peek()
	if t.kind != kind || t.text != text {
		return false
	}
	p.at++
	return true
}

func (p *parser) expect(text string) error {
	if !p.skip(sign, text) {
		return fmt.Errorf("found %q and not %q", p.peek().text, text)
	}
	return nil
}

func (p *parser) name() (string, error) {
	t := p.next()
	if t.kind != word {
		return "", fmt.Errorf("found %q and not a name", t.text)
	}
	return t.text, nil
}

func (p *parser) program() (program, error) {
	result := program{functions: map[string]function{}}
	for p.peek().kind != end {
		if !p.skip(word, "fn") {
			s, err := p.statement()
			if err != nil {
				return program{}, err
			}
			result.statements = append(result.statements, s)
			continue
		}
		name, err := p.name()
		if err != nil {
			return program{}, err
		}
		parameters, err := p.parameters()
		if err != nil {
			return program{}, err
		}
		body, err := p.block()
		if err != nil {
			return program{}, err
		}
		result.functions[name] = function{parameters, body}
	}
	return result, nil
}

func (p *parser) parameters() ([]string, error) {
	if err := p.expect("("); err != nil {
		return nil, err
	}
	var names []string
	for !p.skip(sign, ")") {
		name, err := p.name()
		if err != nil {
			return nil, err
		}
		names = append(names, name)
		p.skip(sign, ",")
	}
	return names, nil
}

func (p *parser) block() ([]statement, error) {
	if err := p.expect("{"); err != nil {
		return nil, err
	}
	var statements []statement
	for !p.skip(sign, "}") {
		s, err := p.statement()
		if err != nil {
			return nil, err
		}
		statements = append(statements, s)
	}
	return statements, nil
}

func (p *parser) statement() (statement, error) {
	name, err := p.name()
	if err != nil {
		return nil, err
	}
	if name != "while" && name != "if" && name != "return" && name != "print" {
		if err := p.expect("="); err != nil {
			return nil, err
		}
	}
	value, err := p.expression()
	if err != nil {
		return nil, err
	}
	switch name {
	case "return":
		return giveBack{value}, nil
	case "print":
		return printOut{value}, nil
	case "while":
		body, err := p.block()
		return while{value, body}, err
	case "if":
		then, err := p.block()
		if err != nil || !p.skip(word, "else") {
			return branch{condition: value, then: then}, err
		}
		otherwise, err := p.block()
		return branch{value, then, otherwise}, err
	}
	return set{name, value}, nil
}

func (p *parser) expression() (expression, error) {
	return p.calculation(p.sum, "==", "<", "<=")
}

func (p *parser) sum() (expression, error) { return p.calculation(p.product, "+", "-") }

func (p *parser) product() (expression, error) { return p.calculation(p.value, "*", "/", "%") }

// Parts with these operators between them, from the left to the right.
func (p *parser) calculation(part func() (expression, error), operators ...string) (expression, error) {
	left, err := part()
	for err == nil && p.peek().kind == sign && slices.Contains(operators, p.peek().text) {
		operator := p.next().text
		var right expression
		right, err = part()
		left = calculation{operator, left, right}
	}
	return left, err
}

func (p *parser) value() (expression, error) {
	t := p.next()
	switch {
	case t.kind == number:
		return constant{t.value}, nil
	case t.kind == word && p.skip(sign, "("):
		var arguments []expression
		for !p.skip(sign, ")") {
			argument, err := p.expression()
			if err != nil {
				return nil, err
			}
			arguments = append(arguments, argument)
			p.skip(sign, ",")
		}
		return call{t.text, arguments}, nil
	case t.kind == word:
		return variable{t.text}, nil
	case t.kind == sign && t.text == "(":
		inside, err := p.expression()
		if err != nil {
			return nil, err
		}
		return inside, p.expect(")")
	}
	return nil, fmt.Errorf("found %q and not a value", t.text)
}

// Running the tree

type machine struct {
	functions map[string]function
	printed   []string
}

var errDivision = errors.New("division by zero")

func truth(yes bool) int64 {
	if yes {
		return 1
	}
	return 0
}

func calculated(operator string, left, right int64) (int64, error) {
	switch operator {
	case "+":
		return left + right, nil
	case "-":
		return left - right, nil
	case "*":
		return left * right, nil
	case "/", "%":
		if right == 0 {
			return 0, errDivision
		}
		if operator == "/" {
			return left / right, nil
		}
		return left % right, nil
	case "==":
		return truth(left == right), nil
	case "<":
		return truth(left < right), nil
	}
	return truth(left <= right), nil
}

func (m *machine) evaluate(e expression, variables map[string]int64) (int64, error) {
	switch e := e.(type) {
	case constant:
		return e.value, nil
	case variable:
		value, ok := variables[e.name]
		if !ok {
			return 0, fmt.Errorf("unknown variable %s", e.name)
		}
		return value, nil
	case calculation:
		left, err := m.evaluate(e.left, variables)
		if err != nil {
			return 0, err
		}
		right, err := m.evaluate(e.right, variables)
		if err != nil {
			return 0, err
		}
		return calculated(e.operator, left, right)
	case call:
		return m.call(e, variables)
	}
	return 0, fmt.Errorf("unknown expression %v", e)
}

func (m *machine) call(c call, variables map[string]int64) (int64, error) {
	f, ok := m.functions[c.function]
	if !ok {
		return 0, fmt.Errorf("unknown function %s", c.function)
	}
	if len(c.arguments) != len(f.parameters) {
		return 0, fmt.Errorf("wrong arguments for %s", c.function)
	}
	own := map[string]int64{}
	for i, argument := range c.arguments {
		value, err := m.evaluate(argument, variables)
		if err != nil {
			return 0, err
		}
		own[f.parameters[i]] = value
	}
	value, _, err := m.runAll(f.body, own)
	return value, err
}

// Says whether the statements gave a value, and which one.
func (m *machine) runAll(statements []statement, variables map[string]int64) (int64, bool, error) {
	for _, s := range statements {
		if value, returned, err := m.runOne(s, variables); returned || err != nil {
			return value, returned, err
		}
	}
	return 0, false, nil
}

func (m *machine) runOne(s statement, variables map[string]int64) (int64, bool, error) {
	switch s := s.(type) {
	case set:
		value, err := m.evaluate(s.value, variables)
		variables[s.name] = value
		return 0, false, err
	case giveBack:
		value, err := m.evaluate(s.value, variables)
		return value, true, err
	case printOut:
		value, err := m.evaluate(s.value, variables)
		m.printed = append(m.printed, strconv.FormatInt(value, 10))
		return 0, false, err
	case branch:
		value, err := m.evaluate(s.condition, variables)
		if err != nil {
			return 0, false, err
		}
		if value != 0 {
			return m.runAll(s.then, variables)
		}
		return m.runAll(s.otherwise, variables)
	case while:
		for {
			value, err := m.evaluate(s.condition, variables)
			if err != nil || value == 0 {
				return 0, false, err
			}
			if value, returned, err := m.runAll(s.body, variables); returned || err != nil {
				return value, returned, err
			}
		}
	}
	return 0, false, fmt.Errorf("unknown statement %v", s)
}

func printed(text string) (string, error) {
	tokens, err := tokensOf(text)
	if err != nil {
		return "", err
	}
	parsed, err := (&parser{tokens: tokens}).program()
	if err != nil {
		return "", err
	}
	m := machine{functions: parsed.functions}
	_, _, err = m.runAll(parsed.statements, map[string]int64{})
	return strings.Join(m.printed, ","), err
}

const example = `
fn power(base, times) {
  result = 1
  while 0 < times {
    result = result * base %% 1000007
    times = times - 1
  }
  return result
}

fn fibonacci(number) {
  if number < 2 { return number }
  return fibonacci(number - 1) + fibonacci(number - 2)
}

number = 0
total = 0
while number < %d {
  if number %% 3 == 0 {
    total = total + power(number, 5)
  } else {
    total = total - number * (2 + 1)
  }
  number = number + 1
}
print total
print fibonacci(12)
`

func main() {
	text := fmt.Sprintf(example, shared.Size())
	shared.Run(func() string {
		result, err := printed(text)
		if err != nil {
			return err.Error()
		}
		return result
	})
}
