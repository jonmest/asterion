package main

import (
	"benchmarks/shared"
	"fmt"
)

func collected(size int64) []int64 {
	var found []int64
	for number := range size {
		if number%3 != 0 {
			found = append(found, number*number%1000)
		}
	}
	return found
}

func main() {
	size := int64(shared.Size())
	shared.Run(func() string {
		found := collected(size)
		return fmt.Sprintf("%d/%d", len(found), found[len(found)/2])
	})
}
