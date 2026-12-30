package main

import (
	"benchmarks/shared"
	"cmp"
	"encoding/csv"
	"fmt"
	"maps"
	"slices"
	"strconv"
	"strings"
	"time"
)

type sale struct {
	date            time.Time
	region, product string
	// Go has no exact numbers with a point in its library, so people count cents.
	cents int64
}

type regionMonth struct {
	region string
	month  int // 12 for each year
}

type problem string

func (p problem) Error() string { return string(p) }

func cents(text string) (int64, error) {
	whole, part, _ := strings.Cut(text, ".")
	euros, err := strconv.ParseInt(whole, 10, 64)
	if err != nil {
		return 0, err
	}
	rest, err := strconv.ParseInt((part + "00")[:2], 10, 64)
	return euros*100 + rest, err
}

func saleOf(row []string) (sale, error) {
	date, err := time.Parse(time.DateOnly, row[0])
	if err != nil {
		return sale{}, problem("date")
	}
	count, err := strconv.ParseInt(row[3], 10, 64)
	if err != nil || count < 1 {
		return sale{}, problem("count")
	}
	price, err := cents(row[4])
	if err != nil {
		return sale{}, problem("price")
	}
	return sale{date, row[1], row[2], price * count}, nil
}

func fixed(cents int64) string {
	sign := ""
	if cents < 0 {
		sign, cents = "-", -cents
	}
	return fmt.Sprintf("%s%d.%02d", sign, cents/100, cents%100)
}

func byMonth(sales []sale) []string {
	incomes := map[regionMonth]int64{}
	for _, s := range sales {
		incomes[regionMonth{s.region, s.date.Year()*12 + int(s.date.Month()) - 1}] += s.cents
	}
	keys := slices.SortedFunc(maps.Keys(incomes), func(one, other regionMonth) int {
		return cmp.Or(strings.Compare(one.region, other.region), cmp.Compare(one.month, other.month))
	})
	var lines []string
	for _, key := range keys {
		change := "new"
		if before, ok := incomes[regionMonth{key.region, key.month - 1}]; ok {
			change = fixed(incomes[key] - before)
			if incomes[key] >= before {
				change = "+" + change
			}
		}
		lines = append(lines, fmt.Sprintf("%d-%02d %-6s %12s %12s",
			key.month/12, key.month%12+1, key.region, fixed(incomes[key]), change))
	}
	return lines
}

func bestProducts(sales []sale, most int) []string {
	incomes := map[string]int64{}
	for _, s := range sales {
		incomes[s.product] += s.cents
	}
	best := slices.SortedFunc(maps.Keys(incomes), func(one, other string) int {
		return cmp.Or(cmp.Compare(incomes[other], incomes[one]), strings.Compare(one, other))
	})
	var lines []string
	for _, product := range best[:min(most, len(best))] {
		lines = append(lines, product+": "+fixed(incomes[product]))
	}
	return lines
}

func busiestDay(sales []sale) string {
	if len(sales) == 0 {
		return "no sales"
	}
	var counts [8]int
	for _, s := range sales {
		day := int(s.date.Weekday())
		if day == 0 {
			day = 7
		}
		counts[day]++
	}
	best := slices.Index(counts[:], slices.Max(counts[:]))
	return fmt.Sprintf("day %d: %d", best, counts[best])
}

func report(text string) ([]string, error) {
	rows, err := csv.NewReader(strings.NewReader(text)).ReadAll()
	if err != nil {
		return nil, err
	}
	var sales []sale
	problems := map[string]int{}
	total := int64(0)
	for _, row := range rows[1:] {
		s, err := saleOf(row)
		if err != nil {
			problems[err.Error()]++
			continue
		}
		sales = append(sales, s)
		total += s.cents
	}
	lines := append(byMonth(sales), bestProducts(sales, 3)...)
	for _, kind := range slices.Sorted(maps.Keys(problems)) {
		lines = append(lines, fmt.Sprintf("%d with a wrong %s", problems[kind], kind))
	}
	return append(lines, busiestDay(sales), "all: "+fixed(total)), nil
}

func rowOf(number int64) string {
	regions := []string{"north", "south", `"east"`}
	products := []string{"tea", `"cake, large"`, "bread", "milk", "coffee"}
	date := fmt.Sprintf("202%d-%02d-%02d", number%3+4, number/7%12+1, number/11%28+1)
	count := fmt.Sprint(number%9 + 1)
	price := fmt.Sprintf("%d.%d", number%40+1, number%90+10)
	if number%61 == 0 {
		date = "2026-02-30"
	}
	if number%53 == 0 {
		count = "many"
	}
	if number%71 == 0 {
		price = "4,50"
	}
	return fmt.Sprintf(`%s,%s,%s,%s,"%s"`, date, regions[number/5%3], products[number/3%5], count, price)
}

func main() {
	rows := []string{"date,region,product,count,price"}
	for _, number := range shared.Numbers(shared.Size(), 1000000) {
		rows = append(rows, rowOf(number))
	}
	text := strings.Join(rows, "\n")
	shared.Run(func() string {
		lines, err := report(text)
		if err != nil {
			panic(err)
		}
		end := strings.Join(lines[len(lines)-2:], "/")
		return fmt.Sprintf("%d/%s/%s", len(lines), strings.Join(strings.Fields(lines[0]), "_"), strings.ReplaceAll(end, " ", ""))
	})
}
