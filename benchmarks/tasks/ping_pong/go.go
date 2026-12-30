package main

import (
	"benchmarks/shared"
	"fmt"
)

func lastAnswer(count int) int64 {
	questions := make(chan int64, 1)
	answers := make(chan int64, 1)
	go func() {
		for number := range questions {
			answers <- number*3%1000003 + 1
		}
	}()
	number := int64(1)
	for range count {
		questions <- number
		number = <-answers
	}
	close(questions)
	return number
}

func main() {
	size := shared.Size()
	shared.Run(func() string { return fmt.Sprint(lastAnswer(size)) })
}
