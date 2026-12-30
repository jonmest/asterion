package main

import (
	"benchmarks/shared"
	"fmt"
)

type shape interface{ isShape() }

type circle struct{ radius int64 }
type square struct{ side int64 }
type rectangle struct{ width, height int64 }
type nothing struct{}

func (circle) isShape()    {}
func (square) isShape()    {}
func (rectangle) isShape() {}
func (nothing) isShape()   {}

func area(s shape) int64 {
	switch s := s.(type) {
	case circle:
		return s.radius * s.radius * 3
	case square:
		return s.side * s.side
	case rectangle:
		return s.width * s.height
	default:
		return 0
	}
}

func shapeOf(number int64) shape {
	length := number % 100
	switch number % 4 {
	case 0:
		return circle{length}
	case 1:
		return square{length}
	case 2:
		return rectangle{length, 2}
	default:
		return nothing{}
	}
}

func main() {
	var shapes []shape
	for _, number := range shared.Numbers(shared.Size(), 100000) {
		shapes = append(shapes, shapeOf(number))
	}
	shared.Run(func() string {
		var total int64
		for _, s := range shapes {
			total += area(s)
		}
		return fmt.Sprint(total)
	})
}
