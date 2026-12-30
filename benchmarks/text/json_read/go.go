package main

import (
	"benchmarks/shared"
	"encoding/json"
	"fmt"
	"strings"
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

func textOf(number int64) string {
	note := "null"
	if number%4 == 0 {
		note = fmt.Sprintf(`"say \"please\" to customer %d"`, number)
	}
	var lines []string
	for at := range number%3 + 1 {
		lines = append(lines, fmt.Sprintf(`{"product":"product %d","count":%d,"price":%d.25}`, at, at+1, number%100))
	}
	return fmt.Sprintf(`{"id":%d,"customer":"customer %d","note":%s,"is_paid":%t,"lines":[%s]}`,
		number, number, note, number%2 == 0, strings.Join(lines, ","))
}

func total(orders []order) float64 {
	sum := 0.0
	for _, o := range orders {
		if o.IsPaid && o.Note != nil {
			for _, l := range o.Lines {
				sum += l.Price * float64(l.Count)
			}
		}
	}
	return sum
}

func main() {
	var texts []string
	for _, number := range shared.Numbers(shared.Size(), 100000) {
		texts = append(texts, textOf(number))
	}
	text := []byte("[" + strings.Join(texts, ",") + "]")
	shared.Run(func() string {
		var orders []order
		if err := json.Unmarshal(text, &orders); err != nil {
			panic(err)
		}
		return fmt.Sprintf("%.2f", total(orders))
	})
}
