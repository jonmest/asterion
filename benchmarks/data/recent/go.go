package main

import (
	"benchmarks/shared"
	"container/list"
	"fmt"
)

type entry struct{ key, value int64 }

// The usual cache of Go: a list in the order of use, and a map to its elements.
type cache struct {
	entries map[int64]*list.Element
	byUse   *list.List
	most    int
}

func newCache(most int) *cache {
	return &cache{map[int64]*list.Element{}, list.New(), most}
}

func (c *cache) get(key int64) (int64, bool) {
	if element, ok := c.entries[key]; ok {
		return element.Value.(entry).value, true
	}
	return 0, false
}

func (c *cache) put(key, value int64) {
	if element, ok := c.entries[key]; ok {
		element.Value = entry{key, value}
		c.byUse.MoveToFront(element)
		return
	}
	c.entries[key] = c.byUse.PushFront(entry{key, value})
	if len(c.entries) > c.most {
		oldest := c.byUse.Back()
		c.byUse.Remove(oldest)
		delete(c.entries, oldest.Value.(entry).key)
	}
}

func hits(wanted []int64, most int) int64 {
	cache := newCache(most)
	var hits int64
	for _, number := range wanted {
		value, ok := cache.get(number)
		if ok {
			hits++
		} else {
			value = number * number
		}
		cache.put(number, value)
	}
	return hits
}

func main() {
	wanted := shared.Numbers(shared.Size(), 2000)
	for i, number := range wanted {
		wanted[i] = number * number / 2000
	}
	shared.Run(func() string { return fmt.Sprint(hits(wanted, 500)) })
}
