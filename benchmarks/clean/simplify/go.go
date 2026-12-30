package main

import (
	"benchmarks/shared"
	"fmt"
)

type expression interface{ isExpression() }

type number struct{ value int64 }
type variable struct{ name int64 }
type sum struct{ one, other expression }
type product struct{ one, other expression }

func (*number) isExpression()   {}
func (*variable) isExpression() {}
func (*sum) isExpression()      {}
func (*product) isExpression()  {}

func made(depth, value int64) expression {
	switch {
	case depth == 0 && value%3 == 0:
		return &variable{value % 5}
	case depth == 0:
		return &number{value % 7}
	case depth%4 == 0:
		return &product{made(depth-1, value+1), made(depth-1, value+2)}
	default:
		return &sum{made(depth-1, value+1), made(depth-1, value*2%1000)}
	}
}

// A sum whose last part is a number, taken apart.
func endsWithNumber(e expression) (expression, int64, bool) {
	if s, ok := e.(*sum); ok {
		if n, ok := s.other.(*number); ok {
			return s.one, n.value, true
		}
	}
	return nil, 0, false
}

// The same with all numbers of a sum or a product at its end.
func ordered(e expression) expression {
	switch e := e.(type) {
	case *sum:
		return orderedSum(ordered(e.one), ordered(e.other))
	case *product:
		one, other := ordered(e.one), ordered(e.other)
		a, isA := one.(*number)
		b, isB := other.(*number)
		switch {
		case isA && isB:
			return &number{a.value * b.value % 1000}
		case isA:
			return &product{other, one}
		}
		return &product{one, other}
	}
	return e
}

func orderedSum(one, other expression) expression {
	a, isA := one.(*number)
	b, isB := other.(*number)
	first, lastOfOne, oneEnds := endsWithNumber(one)
	second, lastOfOther, otherEnds := endsWithNumber(other)
	switch {
	case isA && isB:
		return &number{(a.value + b.value) % 1000}
	case isA && otherEnds:
		return &sum{second, &number{(a.value + lastOfOther) % 1000}}
	case oneEnds && isB:
		return &sum{first, &number{(lastOfOne + b.value) % 1000}}
	case oneEnds && otherEnds:
		return &sum{&sum{first, second}, &number{(lastOfOne + lastOfOther) % 1000}}
	case isA:
		return &sum{other, one}
	}
	return &sum{one, other}
}

func parts(e expression) int64 {
	switch e := e.(type) {
	case *sum:
		return parts(e.one) + parts(e.other) + 1
	case *product:
		return parts(e.one) + parts(e.other) + 1
	}
	return 1
}

func main() {
	size := int64(shared.Size())
	shared.Run(func() string {
		e := made(size, 1)
		return fmt.Sprintf("%d/%d", parts(e), parts(ordered(e)))
	})
}
