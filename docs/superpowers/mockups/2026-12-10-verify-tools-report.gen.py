import json, re, sys
S = '<run1 결과 폴더의 부모>'
W = '<워크트리 루트>'
raw = json.load(open(S + '/run1/raw.json'))
style = re.search(r'const STYLE: &str = r#"(.*?)"#;', open(W + '/crates/verify/src/report.rs').read(), re.S).group(1)
TOOLS = ['handicap', 'k6', 'jmeter']
TITLE = {'handicap': 'Handicap', 'k6': 'k6', 'jmeter': 'JMeter'}

def g(n):
    return f'{n:,}'
def val(v, unit):
    if unit == 'count':
        return g(int(v))
    return f'{v/1000:,.3f}ms'
def diff(d, unit):
    if d == 0:
        return '0'
    s = '+' if d > 0 else '−'
    return s + (g(int(abs(d))) if unit == 'count' else f'{abs(d)/1000:,.3f}ms')

# ---- 극단값 시험(손으로 만든 값) ----
def cell(tool, t, m):
    return {'tool': tool, 'state': 'value', 'truth': t, 'measured': m}
def na(tool):
    return {'tool': tool, 'state': 'not_applicable', 'truth': None, 'measured': None}
def gone(tool):
    return {'tool': tool, 'state': 'gone'}
extreme = {
    'id': 'slow_body', 'title': '큰 본문 지연 전송 (극단값 예시 — 실제 값 아님)',
    'condition': '헤더 10ms, 본문 1MiB를 300ms에 걸쳐 전송 · VU 10 · 30초 · 새 연결 요청이 섞이는 모든 경우를 포함한 아주 긴 조건 설명 글',
    'tools': {
        'order': ['jmeter', 'handicap', 'k6'],
        'runs': [
            {'name': 'handicap', 'state': 'ran', 'reason': None, 'requests': 1234567, 'new_conn_requests': 1234567, 'wake': 'p99.9 12,345µs · PC가 바빴다 · 멈춤 3번(가장 긴 123.456ms)'},
            {'name': 'k6', 'state': 'ran', 'reason': None, 'requests': 1234570, 'new_conn_requests': 20, 'wake': 'p99.9 564µs'},
            {'name': 'jmeter', 'state': 'failed', 'reason': '정한 시간 안에 끝나지 않아 죽임', 'requests': None, 'new_conn_requests': None, 'wake': None},
        ],
        'rows': [
            {'label': '요청 수', 'unit': 'count', 'handicap_largest': None, 'cells': [cell('handicap', 1234567, 1234564), cell('k6', 1234570, 1234570), gone('jmeter')]},
            {'label': '상태 코드 200', 'unit': 'count', 'handicap_largest': None, 'cells': [cell('handicap', 1234000, 1234000), cell('k6', 1234003, 1234003), gone('jmeter')]},
            {'label': '응답 없음(상태 0)', 'unit': 'count', 'handicap_largest': None, 'cells': [cell('handicap', 567, 564), cell('k6', 567, 567), gone('jmeter')]},
            {'label': '본문까지 평균', 'unit': 'micros', 'handicap_largest': None, 'cells': [cell('handicap', 59876543, 59999999), na('k6'), gone('jmeter')]},
            {'label': '본문까지 p99', 'unit': 'micros', 'handicap_largest': None, 'cells': [cell('handicap', 60000000, 60000000), na('k6'), gone('jmeter')]},
            {'label': '본문까지 최대', 'unit': 'micros', 'handicap_largest': None, 'cells': [cell('handicap', 60000000, 60000000), na('k6'), gone('jmeter')]},
            {'label': '헤더까지 평균', 'unit': 'micros', 'handicap_largest': None, 'cells': [cell('handicap', 12331, 12800), na('k6'), gone('jmeter')]},
        ],
    },
}
def real(cid):
    c = next(c for c in raw['cases'] if c['id'] == cid)
    for r in c['tools']['runs']:
        w = r['wake_delay']
        r['wake'] = f"p99.9 {g(w['p999_us'])}µs" + (' · PC가 바빴다' if w['busy'] else '') + (f" · 멈춤 {w['stalls']['count']}번" if w['stalls']['count'] else '')
    return c
cases = [real('arrival'), real('slow_body'), extreme]

def chip_run(r):
    if r['state'] == 'ran':
        return ''
    word = '실행 실패' if r['state'] == 'failed' else '돌리지 않음'
    return f'<span class="chip {"bad" if r["state"]=="failed" else "skip"}">{word}</span> <span class="meta">{r["reason"]}</span>'

def runs_table(c):
    t = c['tools']
    out = ['<table class="runs"><tr><th>도구</th><th>돈 차례</th><th>요청 수</th><th>새 연결 요청</th><th class="l">깨어남 지연(그 도구가 도는 동안의 PC)</th></tr>']
    for r in t['runs']:
        pos = t['order'].index(r['name']) + 1
        if r['state'] == 'ran':
            out.append(f'<tr><td>{TITLE[r["name"]]}</td><td>{pos}번째</td><td>{g(r["requests"])}</td><td>{g(r["new_conn_requests"])}</td><td class="l">{r["wake"]}</td></tr>')
        else:
            out.append(f'<tr><td>{TITLE[r["name"]]}</td><td>{pos}번째</td><td colspan="3" class="l">{chip_run(r)}</td></tr>')
    out.append('</table>')
    return '\n'.join(out)

def mark(row):
    h = row['handicap_largest']
    if h is True:
        return '<span class="chip big">가장 큼</span>'
    if h is None:
        return '<span class="meta">견줄 수 없음</span>'
    return ''

def groups(rows):
    cur = None
    for r in rows:
        k = '본문까지' if r['label'].startswith('본문까지') else '헤더까지' if r['label'].startswith('헤더까지') else '건수'
        if k != cur:
            cur = k
            yield k, None
        yield k, r
SUB = {'건수': '건수', '본문까지': '응답 시간 — 본문을 다 받을 때까지', '헤더까지': '응답 시간 — 응답 머리까지'}
def short(label):
    return label.replace('본문까지 ', '').replace('헤더까지 ', '')
def by_tool(row):
    return {c['tool']: c for c in row['cells']}

def table_a(c):
    out = ['<table class="ta"><tr><th>줄</th><th>Handicap</th><th>k6</th><th>JMeter</th><th>표시</th></tr>']
    for k, r in groups(c['tools']['rows']):
        if r is None:
            out.append(f'<tr class="sub"><td colspan="5">{SUB[k]}</td></tr>'); continue
        cells = by_tool(r); tds = []
        for tool in TOOLS:
            x = cells[tool]
            if x['state'] == 'value':
                d = x['measured'] - x['truth']
                tds.append(f'<td><b>{diff(d, r["unit"])}</b><br><span class="meta">{val(x["truth"], r["unit"])} → {val(x["measured"], r["unit"])}</span></td>')
            elif x['state'] == 'not_applicable':
                tds.append('<td class="na">해당 없음</td>')
            else:
                tds.append('<td class="na">—</td>')
        cls = ' class="mk"' if r['handicap_largest'] is True else ''
        out.append(f'<tr{cls}><td>{short(r["label"])}</td>{"".join(tds)}<td>{mark(r)}</td></tr>')
    out.append('</table>')
    return '\n'.join(out)

def table_b(c):
    out = ['<table class="tb"><tr><th>줄</th><th>도구</th><th>정답 서버</th><th>도구의 값</th><th>차이</th><th>표시</th></tr>']
    for k, r in groups(c['tools']['rows']):
        if r is None:
            out.append(f'<tr class="sub"><td colspan="6">{SUB[k]}</td></tr>'); continue
        cells = by_tool(r)
        for i, tool in enumerate(TOOLS):
            x = cells[tool]
            first = f'<td rowspan="3" class="lab">{short(r["label"])}</td>' if i == 0 else ''
            last = f'<td rowspan="3">{mark(r)}</td>' if i == 0 else ''
            if x['state'] == 'value':
                d = x['measured'] - x['truth']
                body = f'<td>{val(x["truth"], r["unit"])}</td><td>{val(x["measured"], r["unit"])}</td><td><b>{diff(d, r["unit"])}</b></td>'
            elif x['state'] == 'not_applicable':
                body = '<td colspan="3" class="na l">해당 없음</td>'
            else:
                body = '<td colspan="3" class="na l">—</td>'
            cls = ['g3' if i == 2 else '']
            if r['handicap_largest'] is True and tool == 'handicap': cls.append('mk')
            out.append(f'<tr class="{" ".join(cls)}">{first}<td class="tl">{TITLE[tool]}</td>{body}{last}</tr>')
    out.append('</table>')
    return '\n'.join(out)

def table_c(c):
    out = ['<table class="tc"><tr><th rowspan="2">줄</th><th colspan="3" class="grp">Handicap</th><th colspan="3" class="grp">k6</th><th colspan="3" class="grp">JMeter</th><th rowspan="2">표시</th></tr>',
           '<tr>' + '<th class="grp">정답</th><th>값</th><th>차이</th>' * 3 + '</tr>']
    for k, r in groups(c['tools']['rows']):
        if r is None:
            unit = '' if k == '건수' else ' <span class="meta">(ms)</span>'
            out.append(f'<tr class="sub"><td colspan="11">{SUB[k]}{unit}</td></tr>'); continue
        cells = by_tool(r); tds = []
        for tool in TOOLS:
            x = cells[tool]
            if x['state'] == 'value':
                d = x['measured'] - x['truth']
                f = (lambda v: val(v, r['unit']).replace('ms', ''))
                tds.append(f'<td class="grp">{f(x["truth"])}</td><td>{f(x["measured"])}</td><td><b>{diff(d, r["unit"]).replace("ms","")}</b></td>')
            elif x['state'] == 'not_applicable':
                tds.append('<td colspan="3" class="na grp">해당 없음</td>')
            else:
                tds.append('<td colspan="3" class="na grp">—</td>')
        cls = ' class="mk"' if r['handicap_largest'] is True else ''
        m = '<span class="chip big">가장 큼</span>' if r['handicap_largest'] is True else ('<span class="meta">견줄 수 없음</span>' if r['handicap_largest'] is None else '')
        out.append(f'<tr{cls}><td>{short(r["label"])}</td>{"".join(tds)}<td>{m}</td></tr>')
    out.append('</table>')
    return '\n'.join(out)

ARRIVAL_NOTE = '<p class="pcnote">이 시험의 JMeter는 조건이 다르다: 요청마다 새 연결을 맺고(모든 값이 연결 맺는 시간을 품는다), 동시에 도는 수의 상한이 없으며(Handicap·k6는 20), 일정이 끝나면 진행 중인 요청을 끊는다(「응답 없음」 2건).</p>'

def case_block(n, c, table):
    t = c['tools']
    order = ' → '.join(TITLE[x] for x in t['order'])
    head = f'<h4>{n}. {c["title"]} <span class="meta" style="font-weight:400">· {c["condition"]}</span></h4>'
    note = ARRIVAL_NOTE if c['id'] == 'arrival' else ''
    return f'{head}\n<p class="note">돈 차례: {order}</p>\n{runs_table(c)}\n{note}\n{table(c)}'

SUMMARY = '''  <h3>도구 견주기 요약</h3>
  <table>
    <tr><th>도구</th><th class="l">상태</th><th>돌린 시험</th><th>실행 실패</th></tr>
    <tr><td>Handicap</td><td class="l">0.19.0</td><td>5</td><td>0</td></tr>
    <tr><td>k6</td><td class="l">2.4.0</td><td>5</td><td>0</td></tr>
    <tr><td>JMeter</td><td class="l">5.6.3</td><td>5</td><td>0</td></tr>
  </table>
  <p class="note">도구를 찾지 못했을 때의 줄 모양: <b>JMeter</b> — <span class="chip skip">돌리지 않음</span> PATH에서 찾지 못함 · 돌린 시험 0 · 실행 실패 0</p>
  <div class="verdict tools">
    <div class="big">12 / 84줄</div>
    <div class="txt"><b>Handicap의 차이가 가장 큰 줄</b>(견준 84줄 가운데). 모두 「응답 머리까지」 줄이다. 이 표시는 볼 곳을 가리킬 뿐 Handicap의 판정(위 260 / 260 항목 일치)을 바꾸지 않는다 — 차이에는 도구마다 다른 정의가 함께 들어 있다(아래 「도구별 응답 시간의 정의」). 견줄 도구가 하나도 없으면 이 자리에 「견줄 수 없음」이라고 적는다.</div>
  </div>'''

DEFS = '''  <h3>도구별 응답 시간의 정의</h3>
  <table class="defs">
    <tr><th></th><th class="l">Handicap 0.19.0</th><th class="l">k6 2.4.0</th><th class="l">JMeter 5.6.3</th></tr>
    <tr><td>본문까지</td><td class="l">요청을 보내기 시작하기 전부터 본문을 다 받을 때까지</td><td class="l"><code>http_req_duration</code> — 요청을 보내기 시작할 때부터 본문을 다 받을 때까지</td><td class="l">결과 파일의 <code>elapsed</code> — 본문을 다 받을 때까지</td></tr>
    <tr><td>응답 머리까지</td><td class="l">요청을 보내기 시작하기 전부터 응답 머리를 받을 때까지</td><td class="l"><code>http_req_waiting</code> — 요청을 다 보낸 뒤부터 응답의 첫 바이트까지</td><td class="l">없음(해당 없음) — <code>Latency</code>는 응답 머리까지의 시간이 아니다</td></tr>
    <tr><td>새 연결의 첫 요청</td><td class="l">연결 맺는 시간이 들어간다</td><td class="l">들어가지 않는다(따로 잰다)</td><td class="l">들어간다</td></tr>
    <tr><td>값의 자릿수</td><td class="l">유효 숫자 셋(히스토그램)</td><td class="l">µs</td><td class="l">정수 ms — 차이에 1ms까지의 자릿수 몫이 들어간다</td></tr>
    <tr><td>백분위 계산</td><td class="l">히스토그램에서</td><td class="l">표본 사이를 보간</td><td class="l">검증 도구가 표본에서 직접(정답과 같은 식)</td></tr>
    <tr><td>맞댄 정답 구간</td><td class="l" colspan="3">본문까지 = 정답 서버가 요청을 다 읽은 때부터 본문 마지막 조각을 쓰기 직전까지 · 응답 머리까지 = 요청을 다 읽은 때부터 응답 머리를 쓰기 직전까지. 백분위의 정답은 가장 가까운 순번이다. 도구마다 그 도구가 보낸 요청의 기록에서 따로 계산한다.</td></tr>
  </table>'''

LIMITS = '''  <h3>결과 해석의 범위와 한계</h3>
  <ul class="plain">
    <li>이 결과만으로 판단할 수 없는 것: 한 PC에서 한 번 돌린 결과다 · 정답 서버도 같은 PC에서 돈다 · k6·JMeter의 차이에는 허용 폭이 없다(일치·불일치를 붙이지 않는다) · 차이에는 도구마다 다른 정의가 함께 들어 있다 · 부하를 만드는 힘(최대 초당 요청 수)은 재지 않았다 · 여러 스텝 시나리오는 견주지 않았다.</li>
  </ul>'''

def sheet(name, anchor, table, blurb):
    blocks = '\n'.join(case_block(n, c, table) for n, c in zip([4, 3, 3], cases))
    return f'''<h1 class="opt" id="{anchor}">{name}</h1>
<p class="note" style="max-width:980px;margin:0 auto 8px">{blurb}</p>
<div class="sheet">
  <h2>Handicap 측정 검증 결과 보고서 <span class="meta">· 도구 견주기 판</span></h2>
  <div class="meta">Handicap 0.19.0 · macos · 논리 코어 {raw["cores"]} · 소요 7분 11초</div>
  <div class="verdict"><div class="big">260 / 260 항목 일치</div><div class="txt">(Handicap의 기존 판정 — 지금 보고서와 같은 자리·같은 글)</div></div>
{SUMMARY}
{DEFS}
  <h3>도구 견주기 — 시험별</h3>
  <p class="legend">차이 = 도구의 값 − 정답 서버의 값. 정답은 도구마다 그 도구가 보낸 요청의 기록에서 따로 계산한다(도구마다 다른 실행이라 정답 값도 조금씩 다르다). 「가장 큼」 = 그 줄에서 Handicap의 차이가 다른 도구의 차이보다 정해 둔 여유 넘게 크다.</p>
{blocks}
{LIMITS}
</div>'''

EXTRA = '''
  h1.opt { max-width:980px; margin:36px auto 6px; font-size:17px; }
  h4 { margin:22px 0 4px; font-size:14px; }
  .pick { max-width:980px; margin:18px auto 0; font-size:14px; } .pick a { margin-right:14px; }
  body > .note { max-width:980px; margin:8px auto; }
  .verdict.tools { background:#eef0fb; border-color:#c7cbf3; } .verdict.tools .big { color:var(--accent); }
  .chip.big { background:#eef0fb; color:var(--accent); }
  tr.mk td { background:#f6f7fe; }
  td.na { color:var(--sub); }
  table.runs { margin:4px 0 8px; } table.runs td, table.runs th { font-size:12.5px; padding:3px 10px; }
  table.ta td { vertical-align:top; } table.ta td .meta { font-size:11.5px; }
  table.tb td.lab { text-align:left; vertical-align:top; font-weight:600; } table.tb td.tl { text-align:left; }
  table.tb tr:not(.g3):not(.sub) td:not([rowspan]) { border-bottom-color:#eef1f6; }
  table.tc td, table.tc th { padding:5px 6px; font-size:12px; } table.tc .grp { border-left:1px solid var(--line); }
  table.tc th.grp { text-align:center; }
  table.defs td { vertical-align:top; } table.defs td:first-child { white-space:nowrap; font-weight:600; }
  code { font-size:0.92em; }
'''
html = f'''<!doctype html>
<html lang="ko"><head><meta charset="utf-8"><title>목업 — 도구 견주기 보고서 (verify-tools 조각 C)</title>
<style>
{style}
{EXTRA}</style></head>
<body>
<div class="pick">목업 — 도구 견주기 표를 그리는 세 안: <a href="#a">안 A · 도구를 열로(차이 크게)</a><a href="#b">안 B · 도구를 줄로</a><a href="#c">안 C · 아홉 칸 모두</a></div>
<p class="note">세 안은 내용이 같고 「도구 견주기 — 시험별」 표의 모양만 다르다. 요약·정의 표·한계 절은 세 안이 같다. 시험 「4. 초당 도착 수 고정」·「3. 큰 본문 지연 전송」의 숫자는 2026-12-11 이 맥에서 돌린 실제 값(k6 2.4.0 · JMeter 5.6.3)이고, 마지막 「극단값 예시」는 7자리 요청 수 · 60초 응답 · 실행 실패 · 해당 없음 · 견줄 수 없음이 섞인 모양을 보려고 손으로 만든 값이다. 실제 보고서에는 시험 다섯이 모두 실리고, 이 절은 기존 「시험별 상세」(Handicap의 판정 표) 뒤에 온다.</p>
{sheet('안 A · 도구를 열로 — 차이를 크게, 정답 → 값은 그 아래 작게', 'a', table_a, '한 줄에 세 도구의 차이가 나란히 놓여 가로로 바로 견준다. 정답과 값은 작은 글씨다.')}
{sheet('안 B · 도구를 줄로 — 줄마다 도구 셋을 세로로', 'b', table_b, '정답·값·차이가 저마다 제 칸을 갖는다. 표가 세 배 길다(시험 하나에 51줄까지).')}
{sheet('안 C · 아홉 칸 모두 — 도구마다 정답·값·차이', 'c', table_c, '모든 숫자가 한 줄에 같은 크기로 놓인다. 단위(ms)는 소제목으로 올렸다. 칸이 열하나라 글씨가 작다. <b>인쇄 폭(718px)에서 실측: 세 도구의 값이 모두 60초대면 표가 83px 넘친다</b>(안 A·안 B는 같은 값에서 넘치지 않았다).')}
</body></html>'''
open(W + '/docs/superpowers/mockups/2026-12-10-verify-tools-report.html', 'w').write(html)
print(len(html))
