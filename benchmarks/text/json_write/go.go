package main

import (
	"benchmarks/shared"
	"encoding/json"
	"fmt"
)

type line struct {
	Product string  `json:"product"`
	Count   int64   `json:"count"`
	Price   float64 `json:"price"`
}

type order struct {
	ID       int64   `json:"id"`
	Customer string  `json:"customer"`
	Note     *string `json:"note"`
	IsPaid   bool    `json:"is_paid"`
	Lines    []line  `json:"lines"`
}

func orderOf(number int64) order {
	o := order{ID: number, Customer: fmt.Sprintf("customer %d", number), IsPaid: number%2 == 0}
	if number%4 == 0 {
		note := fmt.Sprintf("say \"please\" to customer %d", number)
		o.Note = &note
	}
	for at := range number%3 + 1 {
		o.Lines = append(o.Lines, line{fmt.Sprintf("product %d", at), at + 1, float64(number%100) + 0.25})
	}
	return o
}

func main() {
	var orders []order
	for _, number := range shared.Numbers(shared.Size(), 100000) {
		orders = append(orders, orderOf(number))
	}
	shared.Run(func() string {
		text, err := json.Marshal(orders)
		if err != nil {
			panic(err)
		}
		return fmt.Sprint(len(text))
	})
}
