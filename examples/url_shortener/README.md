# url_shortener

A small web server that gives each valid URL a short code and counts visits. Run it with `asterion run examples/url_shortener` and try:

    curl -s -H 'content-type: application/json' http://127.0.0.1:8083/links -d '{"url":"https://example.com"}'
    curl -i http://127.0.0.1:8083/1
    curl -s http://127.0.0.1:8083/links/1/stats

A URL must start with `http://` or `https://` and have at most 2,000 characters. `GET /<code>` answers 302 with `location`; the stats answer is JSON with `hits`.
Tests call the request function through the in-memory handler of `Links`, without sockets: `asterion test examples/url_shortener`.
