package main

import (
	"benchmarks/shared"
	"fmt"
)

func ways(all, columns, left, right int32) int32 {
	if columns == all {
		return 1
	}
	var sum int32
	for free := all &^ (columns | left | right); free != 0; free &= free - 1 {
		place := free & -free
		sum += ways(all, columns|place, (left|place)<<1, (right|place)>>1)
	}
	return sum
}

func main() {
	size := shared.Size()
	shared.Run(func() string { return fmt.Sprint(ways(1<<size-1, 0, 0, 0)) })
}
