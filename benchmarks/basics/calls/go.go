package main

import (
	"benchmarks/shared"
	"fmt"
)

func fibonacci(number int32) int64 {
	if number < 2 {
		return int64(number)
	}
	return fibonacci(number-1) + fibonacci(number-2)
}

func main() {
	size := int32(shared.Size())
	shared.Run(func() string { return fmt.Sprint(fibonacci(size)) })
}
