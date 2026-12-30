package main

import (
	"benchmarks/shared"
	"fmt"
)

// What comes after a step waits until all later steps are done: a call that is not the last thing.
func result(count, last int64) int64 {
	if count == 0 {
		return last
	}
	later := result(count-1, last)
	return ((count-1)*503 + later*37) % 1009
}

func main() {
	size := shared.Size()
	shared.Run(func() string {
		last := int64(42)
		for range size {
			last = result(1000, last)
		}
		return fmt.Sprint(last)
	})
}
