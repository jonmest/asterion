package main

import (
	"benchmarks/shared"
	"fmt"
)

func fits(row int64, queens []int64) bool {
	for at, queen := range queens {
		away := int64(len(queens) - at)
		if row == queen || row == queen+away || row == queen-away {
			return false
		}
	}
	return true
}

func ways(size, columns int64, queens []int64) int64 {
	if columns == 0 {
		return 1
	}
	var sum int64
	for row := range size {
		if fits(row, queens) {
			sum += ways(size, columns-1, append(queens, row))
		}
	}
	return sum
}

func main() {
	size := int64(shared.Size())
	shared.Run(func() string { return fmt.Sprint(ways(size, size, nil)) })
}
