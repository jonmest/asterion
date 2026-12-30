package main

import (
	"benchmarks/shared"
	"fmt"
	"math"
)

func cell(row, column int) float64 {
	return 1.0 / float64((row+column)*(row+column+1)/2+row+1)
}

func turned(row, column int) float64 {
	return cell(column, row)
}

func times(vector []float64, cell func(row, column int) float64) []float64 {
	result := make([]float64, len(vector))
	for row := range result {
		sum := 0.0
		for column, number := range vector {
			sum += cell(row, column) * number
		}
		result[row] = sum
	}
	return result
}

func timesBoth(vector []float64) []float64 {
	return times(times(vector, cell), turned)
}

func product(one, other []float64) float64 {
	sum := 0.0
	for i, number := range one {
		sum += number * other[i]
	}
	return sum
}

func norm(size int) float64 {
	first := make([]float64, size)
	for i := range first {
		first[i] = 1
	}
	var second []float64
	for range 10 {
		second = timesBoth(first)
		first = timesBoth(second)
	}
	return math.Sqrt(product(first, second) / product(second, second))
}

func main() {
	size := shared.Size()
	shared.Run(func() string { return fmt.Sprintf("%.9f", norm(size)) })
}
