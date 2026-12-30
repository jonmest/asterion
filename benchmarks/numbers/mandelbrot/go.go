package main

import (
	"benchmarks/shared"
	"fmt"
)

func stays(x, y float64) bool {
	real, imaginary := 0.0, 0.0
	for range 50 {
		real, imaginary = real*real-imaginary*imaginary+x, 2.0*real*imaginary+y
		if real*real+imaginary*imaginary > 4.0 {
			return false
		}
	}
	return true
}

func inside(size int) int {
	place := func(at int) float64 { return 2.0 * float64(at) / float64(size) }
	count := 0
	for row := range size {
		for column := range size {
			if stays(place(column)-1.5, place(row)-1.0) {
				count++
			}
		}
	}
	return count
}

func main() {
	size := shared.Size()
	shared.Run(func() string { return fmt.Sprint(inside(size)) })
}
