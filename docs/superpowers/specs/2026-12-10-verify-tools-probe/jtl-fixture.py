"""JTL을 저장소에 실을 수 있게 다듬는다: timeStamp는 첫 표본부터의 ms로, URL은 고정 값으로.
쓰는 법: python3 -I jtl-fixture.py <받은 .jtl> <쓸 파일> [머리글 뒤에 남길 줄 수]
"""

import csv
import sys

src, dst = sys.argv[1], sys.argv[2]
keep = int(sys.argv[3]) if len(sys.argv) > 3 else None
with open(src, newline="") as f:
    rows = list(csv.reader(f))
head, body = rows[0], rows[1:]
if keep is not None:
    body = body[:keep]
ts, url = head.index("timeStamp"), head.index("URL")
first = min(int(r[ts]) for r in body)
for r in body:
    r[ts] = str(int(r[ts]) - first)
    r[url] = "http://127.0.0.1:1/t"
with open(dst, "w", newline="") as f:
    w = csv.writer(f, lineterminator="\n")
    w.writerow(head)
    w.writerows(body)
