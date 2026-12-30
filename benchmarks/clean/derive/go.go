package main

import (
	"benchmarks/shared"
	"fmt"
)

type expression interface{ isExpression() }

type number struct{ value int64 }
type variable struct{}
type sum struct{ f, g expression }
type product struct{ f, g expression }
type power struct{ f, g expression }
type logarithm struct{ f expression }

func (*number) isExpression()    {}
func (*variable) isExpression()  {}
func (*sum) isExpression()       {}
func (*product) isExpression()   {}
func (*power) isExpression()     {}
func (*logarithm) isExpression() {}

func is(e expression, value int64) bool {
	n, ok := e.(*number)
	return ok && n.value == value
}

func sumOf(one, other expression) expression {
	a, isA := one.(*number)
	b, isB := other.(*number)
	switch {
	case isA && isB:
		return &number{a.value + b.value}
	case is(one, 0):
		return other
	case is(other, 0):
		return one
	}
	return &sum{one, other}
}

func productOf(one, other expression) expression {
	a, isA := one.(*number)
	b, isB := other.(*number)
	switch {
	case isA && isB:
		return &number{a.value * b.value}
	case is(one, 0), is(other, 0):
		return &number{0}
	case is(one, 1):
		return other
	case is(other, 1):
		return one
	}
	return &product{one, other}
}

func derivative(e expression) expression {
	switch e := e.(type) {
	case *number:
		return &number{0}
	case *variable:
		return &number{1}
	case *sum:
		return sumOf(derivative(e.f), derivative(e.g))
	case *product:
		return sumOf(productOf(e.f, derivative(e.g)), productOf(e.g, derivative(e.f)))
	case *power:
		return productOf(e, sumOf(
			productOf(productOf(e.g, derivative(e.f)), &power{e.f, &number{-1}}),
			productOf(&logarithm{e.f}, derivative(e.g)),
		))
	case *logarithm:
		return productOf(derivative(e.f), &power{e.f, &number{-1}})
	}
	panic("no such expression")
}

func parts(e expression) int64 {
	switch e := e.(type) {
	case *sum:
		return parts(e.f) + parts(e.g) + 1
	case *product:
		return parts(e.f) + parts(e.g) + 1
	case *power:
		return parts(e.f) + parts(e.g) + 1
	case *logarithm:
		return parts(e.f) + 1
	}
	return 1
}

func main() {
	size := shared.Size()
	shared.Run(func() string {
		var e expression = &power{&variable{}, &variable{}}
		for range size {
			e = derivative(e)
		}
		return fmt.Sprint(parts(e))
	})
}
