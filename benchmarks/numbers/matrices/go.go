package main

import (
	"benchmarks/shared"
	"fmt"
)

type matrix [][]float64

func matrixOf(size int, change func(row, column float64) float64) matrix {
	rows := make(matrix, size)
	for row := range rows {
		rows[row] = make([]float64, size)
		for column := range rows[row] {
			rows[row][column] = change(float64(row), float64(column))
		}
	}
	return rows
}

func times(one, other matrix) matrix {
	columns := matrixOf(len(other), func(column, row float64) float64 { return other[int(row)][int(column)] })
	product := make(matrix, len(one))
	for r, row := range one {
		product[r] = make([]float64, len(columns))
		for c, column := range columns {
			sum := 0.0
			for at, number := range row {
				sum += number * column[at]
			}
			product[r][c] = sum
		}
	}
	return product
}

func main() {
	size := shared.Size()
	one := matrixOf(size, func(row, column float64) float64 { return (row - column) / 10.0 })
	other := matrixOf(size, func(row, column float64) float64 { return (row + column) / 100.0 })
	shared.Run(func() string {
		product := times(one, other)
		return fmt.Sprintf("%.3f/%.3f", product[size/2][size/2], product[0][1])
	})
}
