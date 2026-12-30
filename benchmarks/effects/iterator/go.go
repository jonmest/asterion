package main

import (
	"benchmarks/shared"
	"fmt"
)

func emitAll(count int64, emit func(int64)) {
	for number := range count {
		emit(number)
	}
}

func main() {
	size := int64(shared.Size())
	shared.Run(func() string {
		var sum int64
		emitAll(size, func(number int64) { sum = (sum*31 + number) % 1000003 })
		return fmt.Sprint(sum)
	})
}
