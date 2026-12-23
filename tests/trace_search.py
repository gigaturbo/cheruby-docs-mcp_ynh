"""Shows where search_documents loses each expected file, stage by stage.

    python3 -I tests/trace_search.py QUERIES INDEX [--embed URL] [--rerank URL] [--prefix TEXT] [--chars N] [--path] [--keep W] [--also] [--also-weight W] [--stems MODE] [--json OUT]

QUERIES is the list `eval_search.py` reads. INDEX is a copy of a user's
published index (`<user>.sqlite`), read-only here. The embedding and
reranking servers are the installed app's, on loopback.

It replays `ranked()` and `search()` of `tools/search.rs`: the 50 best passages by
meaning and the 50 best by keywords (BM25 on the words joined by OR),
merged by reciprocal rank (with `--also`, those of each phrasing in the
case's `also` too, at `--also-weight`; with `--stems`, the keywords' French
and English stems in place of the keyword list or beside it, F-M-39), one
candidate per file and page, the first 30
reordered by the reranker on their first 360 characters, mixed with the
merged order (`--keep`, the server's weight by default), then the best
passage per file. No filter and no folder limit is applied, so it matches
the server only for a token on all the folders and no filters.

For each query it prints the expected file's best rank at each stage
(`-` when absent), then the final top 5 to compare with `eval_search.py`:
    vec    rank of its best passage by meaning, among all passages
    kw     rank of its best passage by keywords, in the top 50
    fused  rank of its best passage after the merge, in the top 50
    cand   its first candidate's place; past 30 the reranker never sees it
    rr     its place after the reranker (mixed with --keep), among the 30
    final  its rank among the files returned
"""

import argparse
import json
import operator
import sqlite3
import struct
import urllib.request

RRF_K = 60.0
RERANK_CANDIDATES = 30


def post(url, body):
    req = urllib.request.Request(url, json.dumps(body).encode(), {"Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=60) as resp:
        return json.load(resp)


def unit(v):
    norm = sum(x * x for x in v) ** 0.5
    return [x / norm for x in v]


def matches(path, expect):
    return any(path == e or path.startswith(e.rstrip("/") + "/") for e in expect)


def first(seq, expect, path_of):
    return next((n for n, x in enumerate(seq, 1) if matches(path_of(x), expect)), None)


def stem_rule():
    """The words of a text, each as its French and its English stem (once if
    the same), joined by spaces: `index::stems` of the server."""
    import re
    import snowballstemmer
    fr, en = snowballstemmer.stemmer("french"), snowballstemmer.stemmer("english")

    def stems(text):
        out = []
        for w in re.findall(r"[^\W_]+", text.lower()):
            a, b = fr.stemWord(w), en.stemWord(w)
            out += [a] if a == b else [a, b]
        return " ".join(out)
    return stems


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("queries")
    parser.add_argument("index")
    parser.add_argument("--embed", default="http://127.0.0.1:8771")
    parser.add_argument("--rerank", default="http://127.0.0.1:8774")
    parser.add_argument("--prefix", default="task: search result | query: ")
    parser.add_argument("--json", help="also write each query's stages, top 5 and expected passage to this file")
    parser.add_argument("--keep", type=float, default=0.75, help="weight of the merged order beside the reranker's (the server's RERANK_KEEP)")
    parser.add_argument("--chars", type=int, default=360, help="characters of each candidate the reranker reads")
    parser.add_argument("--path", action="store_true", help="put the file's folders before each candidate the reranker reads")
    parser.add_argument("--also", action="store_true", help="search each case's other phrasings too (F-M-40)")
    parser.add_argument("--also-weight", type=float, default=1.0, help="weight of the other phrasings' lists")
    parser.add_argument("--stems", choices=["replace", "add"],
                        help="search the keywords' stems in place of the keyword list, or as a third list (F-M-39)")
    args = parser.parse_args()
    with open(args.queries, encoding="utf-8") as f:
        cases = json.load(f)

    db = sqlite3.connect(f"file:{args.index}?mode=ro", uri=True)
    rows = db.execute(
        "SELECT p.id, f.path, coalesce(p.page, 0), p.text, p.vector FROM passages p "
        "JOIN files f ON f.id = p.file WHERE f.status = 'indexed'").fetchall()
    info = {r[0]: (r[1], r[2], r[3]) for r in rows}
    vectors = [(r[0], struct.unpack(f"<{len(r[4]) // 4}f", r[4])) for r in rows]
    path = lambda pid: info[pid][0]
    if args.stems:
        stems = stem_rule()
        db.execute("ATTACH ':memory:' AS s")
        db.execute("CREATE VIRTUAL TABLE s.stems USING fts5(text, tokenize='unicode61 remove_diacritics 2')")
        db.executemany("INSERT INTO s.stems (rowid, text) VALUES (?, ?)", ((r[0], stems(r[3])) for r in rows))
    print(f"{len(rows)} passages\n")
    finals, report = [], []
    print(f"{'vec':>5} {'kw':>3} {'fused':>5} {'cand':>4} {'rr':>3} {'final':>5}  query")

    for case in cases:
        query, expect = case["query"].strip(), case["expect"]
        phrasings = [query] + [a.strip() for a in case.get("also", []) if args.also]
        data = post(f"{args.embed}/v1/embeddings", {"input": [args.prefix + p for p in phrasings]})["data"]
        scores, by_vec, by_kw = {}, None, None
        for n, (phrasing, d) in enumerate(zip(phrasings, data)):
            weight = 1.0 if n == 0 else args.also_weight
            q = unit(d["embedding"])
            scored = sorted(((sum(map(operator.mul, v, q)), pid) for pid, v in vectors),
                            key=lambda s: -s[0])
            vec = [pid for _, pid in scored]
            for rank, pid in enumerate(vec[:50]):
                scores[pid] = scores.get(pid, 0) + weight / (RRF_K + rank)
            words = [w for w in phrasing.split() if any(c.isalnum() for c in w)]
            fts = " OR ".join('"' + w.replace('"', '""') + '"' for w in words)
            kw = [r[0] for r in db.execute(
                "SELECT p.id FROM passages_fts JOIN passages p ON p.id = passages_fts.rowid "
                "JOIN files f ON f.id = p.file WHERE f.status = 'indexed' AND passages_fts MATCH ? "
                "ORDER BY bm25(passages_fts) LIMIT 50", (fts,))] if words else []
            if args.stems:
                sfts = " OR ".join(f'"{w}"' for w in dict.fromkeys(stems(phrasing).split()))
                by_stem = [r[0] for r in db.execute(
                    "SELECT rowid FROM s.stems WHERE stems MATCH ? ORDER BY bm25(stems) LIMIT 50",
                    (sfts,))] if sfts else []
                if args.stems == "replace":
                    kw = by_stem
                else:
                    for rank, pid in enumerate(by_stem):
                        scores[pid] = scores.get(pid, 0) + weight / (RRF_K + rank)
            for rank, pid in enumerate(kw):
                scores[pid] = scores.get(pid, 0) + weight / (RRF_K + rank)
            # The stage columns show the first phrasing's lists.
            by_vec = by_vec or vec
            by_kw = kw if by_kw is None else by_kw
        fused = [pid for pid, _ in sorted(scores.items(), key=lambda s: -s[1])][:50]

        seen, pages = set(), []
        for pid in fused:
            if (info[pid][0], info[pid][1]) not in seen:
                seen.add((info[pid][0], info[pid][1]))
                pages.append(pid)
        head = pages[:RERANK_CANDIDATES]
        folder = lambda pid: info[pid][0].rpartition("/")[0] + "/" if args.path else ""
        docs = [folder(pid) + info[pid][2][:args.chars] for pid in head]
        results = post(f"{args.rerank}/v1/rerank", {"query": query, "documents": docs})["results"]
        order = [r["index"] for r in sorted(results, key=lambda r: -r["relevance_score"])]
        # --keep mixes the merged order back in, each side by reciprocal rank.
        mixed = {i: 1 / (RRF_K + r) for r, i in enumerate(order)}
        for i in range(len(head)):
            mixed[i] += args.keep / (RRF_K + i)
        reranked = [head[i] for i in sorted(mixed, key=lambda i: -mixed[i])]
        final_pages = reranked + pages[len(head):]
        files = []
        for pid in final_pages:
            if path(pid) not in files:
                files.append(path(pid))

        cand = first(pages, expect, path)
        ranks = [first(by_vec, expect, path), first(by_kw, expect, path), first(fused, expect, path),
                 cand, first(reranked, expect, path), first(files, expect, lambda p: p)]
        cols = [f"{r or '-':>{w}}" for r, w in zip(ranks, (5, 3, 5, 4, 3, 5))]
        print(" ".join(cols) + f"  {query}")
        final = ranks[-1]
        finals.append(final)
        hit = next((pid for pid in by_vec if matches(path(pid), expect)), None)
        report.append({**case, "stages": dict(zip(("vec", "kw", "fused", "cand", "rr", "final"), ranks)),
                       "top5": files[:5], "passage": info[hit][2][:600] if hit else None})
        if not final or final > 5:
            print(f"{'':25}top 5: {', '.join(files[:5])}")
            if cand and cand <= RERANK_CANDIDATES:
                best = next(pid for pid in head if matches(path(pid), expect))
                print(f"{'':25}its candidate: {info[best][2][:args.chars]!r}")
    if args.json:
        with open(args.json, "w", encoding="utf-8") as f:
            json.dump(report, f, ensure_ascii=False, indent=1)
    top5 = sum(1 for r in finals if r and r <= 5)
    mrr = sum(1 / r for r in finals if r) / len(finals)
    top1 = sum(1 for r in finals if r == 1)
    print(f"\n{top5} of {len(finals)} in the top 5, {top1} first, mean reciprocal rank {mrr:.2f}")


if __name__ == "__main__":
    main()
