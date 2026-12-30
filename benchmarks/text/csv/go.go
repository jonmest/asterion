package main

import (
	"benchmarks/shared"
	"encoding/csv"
	"fmt"
	"strconv"
	"strings"
)

type sale struct {
	id    int64
	item  string
	count int64
	price float64
}

func row(number int64) string {
	item := fmt.Sprintf("tea %d", number)
	if number%5 == 0 {
		item = fmt.Sprintf(`"cake, %d ""big"" ones"`, number%10)
	}
	return fmt.Sprintf("%d,%s,%d,%d.5", number, item, number%9, number%100)
}

func read(text string) ([]sale, error) {
	rows, err := csv.NewReader(strings.NewReader(text)).ReadAll()
	if err != nil {
		return nil, err
	}
	var sales []sale
	for _, row := range rows[1:] {
		id, err := strconv.ParseInt(row[0], 10, 64)
		if err != nil {
			return nil, err
		}
		count, err := strconv.ParseInt(row[2], 10, 64)
		if err != nil {
			return nil, err
		}
		price, err := strconv.ParseFloat(row[3], 64)
		if err != nil {
			return nil, err
		}
		sales = append(sales, sale{id, row[1], count, price})
	}
	return sales, nil
}

func main() {
	var rows []string
	for _, number := range shared.Numbers(shared.Size(), 100000) {
		rows = append(rows, row(number))
	}
	text := "id,item,count,price\n" + strings.Join(rows, "\n") + "\n"
	shared.Run(func() string {
		sales, err := read(text)
		if err != nil {
			panic(err)
		}
		length, total := 0, 0.0
		for _, s := range sales {
			length += len(s.item)
			total += float64(s.count) * s.price
		}
		return fmt.Sprintf("%d/%.1f", length, total)
	})
}
