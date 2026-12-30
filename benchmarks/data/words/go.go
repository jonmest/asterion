package main

import (
	"benchmarks/shared"
	"cmp"
	"fmt"
	"slices"
	"strings"
)

type counted struct {
	word  string
	times int
}

func mostCommon(text string, count int) []counted {
	counts := map[string]int{}
	for _, word := range strings.Fields(strings.ToLower(text)) {
		counts[word]++
	}
	var words []counted
	for word, times := range counts {
		words = append(words, counted{word, times})
	}
	slices.SortFunc(words, func(one, other counted) int {
		return cmp.Or(cmp.Compare(other.times, one.times), strings.Compare(one.word, other.word))
	})
	return words[:min(count, len(words))]
}

func main() {
	var words []string
	for _, number := range shared.Numbers(shared.Size(), 3000) {
		word := fmt.Sprintf("word%d", number*number/3000)
		if number%7 == 0 {
			word = strings.ToUpper(word)
		}
		words = append(words, word)
	}
	text := strings.Join(words, " ")
	shared.Run(func() string {
		var shown []string
		for _, one := range mostCommon(text, 3) {
			shown = append(shown, fmt.Sprintf("%s:%d", one.word, one.times))
		}
		return strings.Join(shown, ",")
	})
}
