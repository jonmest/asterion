package main

import (
	"benchmarks/shared"
	"fmt"
)

func half(number int64) (int64, bool) {
	if number%2 != 0 {
		return 0, false
	}
	return number / 2, true
}

func quarter(number int64) (int64, bool) {
	halved, ok := half(number)
	if !ok {
		return 0, false
	}
	return half(halved)
}

func main() {
	size := int64(shared.Size())
	shared.Run(func() string {
		var sum int64
		for number := range size {
			if found, ok := quarter(number); ok {
				sum += found
			} else {
				sum++
			}
		}
		return fmt.Sprint(sum)
	})
}
