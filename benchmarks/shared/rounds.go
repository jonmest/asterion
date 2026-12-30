// Package shared is what `rounds.ast` says, for Go.
package shared

import (
	"fmt"
	"os"
	"strconv"
	"time"
)

// Size is how large the work is.
func Size() int {
	return argument(1)
}

// Run does the work until the time is over.
func Run(work func() string) {
	most := time.Duration(argument(2)) * time.Millisecond
	least := 3
	if most == 0 {
		least = 1
	}
	start := time.Now()
	for done := 0; done < least || time.Since(start) < most; done++ {
		before := time.Now()
		result := work()
		fmt.Println(time.Since(before).Microseconds(), result)
	}
}

// Numbers are from 0 up to `below`, look like chance, and are the same in every language.
func Numbers(count int, below int64) []int64 {
	seed := int64(42)
	found := make([]int64, count)
	for i := range found {
		seed = seed * 16807 % 2147483647
		found[i] = seed % below
	}
	return found
}

func argument(position int) int {
	number, err := strconv.Atoi(os.Args[position])
	if err != nil {
		panic(err)
	}
	return number
}
