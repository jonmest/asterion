package main

import (
	"benchmarks/shared"
	"fmt"
)

type account struct {
	owner    string
	balance  int64
	payments int64
	largest  int64
	isOpen   bool
}

// A struct is copied when it is passed, so whoever has the old one keeps it.
func paid(a account, amount int64) account {
	a.balance += amount
	a.payments++
	a.largest = max(a.largest, amount)
	return a
}

func afterAll(size int64) account {
	a := account{owner: "Ada", isOpen: true}
	for number := range size {
		a = paid(a, number%1000)
	}
	return a
}

func main() {
	size := int64(shared.Size())
	shared.Run(func() string {
		a := afterAll(size)
		return fmt.Sprintf("%s/%d/%d/%d/%t", a.owner, a.balance, a.payments, a.largest, a.isOpen)
	})
}
