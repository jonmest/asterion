package main

import (
	"benchmarks/shared"
	"fmt"
)

type state interface {
	get() int64
	set(value int64)
}

type kept struct{ value int64 }

func (k *kept) get() int64      { return k.value }
func (k *kept) set(value int64) { k.value = value }

func countDown(s state) int64 {
	var steps int64
	for s.get() > 0 {
		value := s.get()
		s.set(value - 1 - value%3)
		steps++
	}
	return steps
}

func main() {
	size := int64(shared.Size())
	shared.Run(func() string { return fmt.Sprint(countDown(&kept{size})) })
}
