"""Render an offline, single-file HTML review report for English evals."""

from __future__ import annotations

import html
from pathlib import Path
from typing import Any


def _e(value: Any) -> str:
    return html.escape("" if value is None else str(value), quote=True)


def _pct(value: Any) -> str:
    try:
        return f"{float(value) * 100:.1f}%"
    except (TypeError, ValueError):
        return "—"


def _metric(result: dict[str, Any], name: str, fallback: str = "—") -> str:
    try:
        value = result["overall"][name]
        if isinstance(value, dict):
            value = value.get("wer" if name == "wer" else "recall")
        return _pct(value)
    except (KeyError, TypeError):
        return fallback


def _case_card(case: dict[str, Any]) -> str:
    cid = _e(case.get("id", ""))
    domain = _e(case.get("domain", ""))
    length = _e(case.get("length", ""))
    speaker = _e(case.get("speaker", ""))
    reference = _e(case.get("reference", ""))
    hypothesis = _e(case.get("hypothesis", ""))
    w = case.get("wer", {}) or {}
    wer = _pct(w.get("wer"))
    kp = case.get("key_phrase_recall", {}) or {}
    recall = _pct(kp.get("recall"))
    misses = kp.get("misses", []) or []
    if misses and isinstance(misses[0], dict):
        misses = [m.get("term", "") for m in misses]
    terms = case.get("terms", []) or []
    if not terms:
        terms = misses
    audio_path = f"audio/{case.get('id', '')}.wav"
    try:
        audio_seconds = float(case.get("audio_seconds", 0) or 0)
    except (TypeError, ValueError):
        audio_seconds = 0
    try:
        decode_ms = float(case.get("decode_ms", 0) or 0)
    except (TypeError, ValueError):
        decode_ms = 0
    phrase_markup = "".join(f'<span class="chip">{_e(t)}</span>' for t in terms)
    miss_markup = "".join(f'<span class="chip missed">{_e(t)}</span>' for t in misses)
    return f'''<article class="case" data-domain="{domain.lower()}" data-length="{length.lower()}" data-errors="{"true" if not case.get("exact_match", False) else "false"}" data-terms="{_e(" ".join(map(str, terms)).casefold())}" data-search="{_e(" ".join([str(case.get(k, "")) for k in ("id", "domain", "speaker", "reference", "hypothesis")] + list(terms)).casefold())}">
      <header class="case-head"><div><div class="eyebrow">{domain or "Uncategorized"} · {length or "Unspecified length"}</div><h2>{cid}</h2><div class="sub">{speaker and "Reader " + speaker or ""}{" · " if speaker and (case.get("source_id") or case.get("book")) else ""}{_e(case.get("book", ""))}{case.get("source_id") and " · Source " + _e(case.get("source_id")) or ""}</div></div><div class="scores"><span><b>{wer}</b> WER</span><span><b>{recall}</b> phrase recall</span><span><b>{"Exact" if case.get("exact_match") else "Different"}</b> match</span></div></header>
      <div class="case-body"><div class="player"><audio controls preload="none" src="{_e(audio_path)}">Audio playback is not supported.</audio><span>{audio_seconds:.1f}s audio · {decode_ms:.0f}ms decode</span></div>
      <div class="transcripts"><section><h3>Reference</h3><p class="diff ref" data-text="{reference}">{reference}</p></section><section><h3>Output</h3><p class="diff hyp" data-text="{hypothesis}">{hypothesis}</p></section></div>
      <details><summary>Raw text and key phrases</summary><div class="raw"><div><b>Reference text</b><p>{reference or "(empty)"}</p></div><div><b>Output text</b><p>{hypothesis or "(empty)"}</p></div><div><b>Local text after command handling</b><p>{_e(case.get("local_text", case.get("hypothesis", "")))}</p></div><div><b>Key phrases</b><p>{phrase_markup or "None"}</p></div><div><b>Missed phrases</b><p>{miss_markup or "None"}</p></div></div></details></div></article>'''


def _visible(text):
    if not text:
        return '<em class="muted">Empty</em>'
    end = text[len(text.rstrip()):].replace(" ", "␠").replace("\n", "↵").replace("\t", "⇥")
    return _e(text.rstrip()) + _e(end)


def _command_card(command: dict[str, Any]) -> str:
    cid = str(command.get("id", ""))
    spoken = command.get("spoken")
    source = "Synthetic speech" if command.get("synthetic_voice") else "Recorded speech"
    passed = bool(command.get("passed"))
    badge = '<span class="badge pass">PASS</span>' if passed else '<span class="badge fail">FAIL</span>'
    spoken_markup = ""
    if isinstance(spoken, dict):
        spoken_pass = bool(spoken.get("passed"))
        spoken_badge = '<span class="badge pass">PASS</span>' if spoken_pass else '<span class="badge fail">FAIL</span>'
        if not spoken_pass and spoken.get("words_match"):
            spoken_badge = '<span class="badge fail">Formatting differs</span>'
        spoken_markup = f'''<div class="spoken"><div class="player"><audio controls preload="none" src="{_e(f"commands/{cid}.wav")}">Audio playback is not supported.</audio><span>{source}</span></div><div class="transcripts"><section><h3>Raw recognition</h3><p class="preserve">{_e(spoken.get("hypothesis", ""))}</p></section><section><h3>Final text</h3><p class="preserve">{_visible(spoken.get("actual", ""))} {spoken_badge}</p></section></div></div>'''
    return f'''<article class="command" id="{_e(cid)}"><header><div><div class="eyebrow">{_e(command.get("category", "Command"))}</div><h3>{_e(cid)}</h3></div>{badge}</header><div class="command-grid"><section><h3>Raw command</h3><pre>{_e(command.get("raw", ""))}</pre></section><section><h3>Expected</h3><pre>{_visible(command.get("expected", ""))}</pre></section><section><h3>Text engine</h3><pre>{_visible(command.get("actual", ""))}</pre></section></div>{spoken_markup}</article>'''


def render(result: dict[str, Any], path: Path) -> None:
    """Write a standalone HTML report to *path* (audio stays relative)."""
    cases = result.get("per_case", []) or []
    domains = sorted({str(c.get("domain", "")) for c in cases if c.get("domain") is not None})
    lengths = sorted({str(c.get("length", "")) for c in cases if c.get("length") is not None})
    domain_options = "<option value=\"\">All domains</option>" + "".join(f'<option value="{_e(d.casefold())}">{_e(d)}</option>' for d in domains)
    length_options = "<option value=\"\">All lengths</option>" + "".join(f'<option value="{_e(d.casefold())}">{_e(d)}</option>' for d in lengths)
    commands = result.get("commands", []) or []
    backend = _e(result.get("backend", "Unknown backend"))
    spoken = [c["spoken"] for c in commands if isinstance(c.get("spoken"), dict)]
    title = f'<h2 class="section-title" id="commands">MicDrop command checks</h2><p>{sum(c["passed"] for c in commands)}/{len(commands)} exact text transformations · {sum(c["passed"] for c in spoken)}/{len(spoken)} exact spoken results</p>'
    title += '<p class="muted">Top badges check the text engine against the supplied script. The audio row tests recognition followed by that same engine. Trailing spaces appear as ␠ and trailing newlines as ↵.</p>'
    if any(c["id"] == "quoted_scratch_literal" for c in commands):
        title += '<p><a href="#quoted_scratch_literal">Inspect the quoted “scratch that” test</a> · <a href="#scratch_end">Check end-of-dictation spacing</a></p>'
    edits = result.get("ordinary_edits", [])
    title += f'<p>Ordinary reader transcripts changed by the local text engine: {len(edits)}/{len(cases)}. {_e(", ".join(edits))}</p>'
    groups = []
    for section in ["by_domain", "by_length"]:
        for name, group in result.get(section, {}).items():
            terms = group["key_phrase_recall"]
            groups.append(f'<tr><td>{_e(name.title())}</td><td>{group["cases"]}</td>'
                          f'<td>{_pct(group["wer"]["wer"])}</td>'
                          f'<td>{terms["hits"]}/{terms["total"]}</td></tr>')
    safety = result.get("safety", [])
    condition = "Clean" if result.get("snr_db") is None else f'{result["snr_db"]:g} dB SNR'
    safety_passed = sum(c["passed"] for c in safety)
    safety_cards = "".join(_command_card(c) for c in sorted(safety, key=lambda c: c["passed"]))
    content = f'''<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>English eval review</title>
<style>
:root{{color-scheme:light dark;--bg:#f5f6f8;--panel:#fff;--ink:#20252d;--muted:#697386;--line:#e2e5ea;--accent:#335eea;--good:#12805c;--bad:#c43c46;--soft:#eef1f6;}}
@media(prefers-color-scheme:dark){{:root{{--bg:#11151b;--panel:#191f28;--ink:#edf1f7;--muted:#a3adbd;--line:#303846;--accent:#91a9ff;--good:#58d2a4;--bad:#ff7c87;--soft:#242c38;}}}}
*{{box-sizing:border-box}}body{{margin:0;background:var(--bg);color:var(--ink);font:15px/1.5 -apple-system,BlinkMacSystemFont,"Segoe UI",sans-serif}}main{{max-width:1120px;margin:0 auto;padding:36px 22px 72px}}h1,h2,h3,p{{margin-top:0}}h1{{font-size:clamp(1.8rem,4vw,2.6rem);letter-spacing:-.04em;margin-bottom:4px}}h2{{font-size:1.25rem;margin:2px 0}}h3{{font-size:.88rem;margin:0 0 8px;color:var(--muted);text-transform:uppercase;letter-spacing:.07em}}.muted,.sub,.eyebrow{{color:var(--muted)}}.eyebrow{{font-size:.76rem;text-transform:uppercase;letter-spacing:.1em;font-weight:700}}.hero{{display:flex;justify-content:space-between;gap:20px;align-items:end;margin-bottom:24px}}.hero p{{margin:0;color:var(--muted)}}.backend{{border:1px solid var(--line);padding:7px 11px;border-radius:999px;font-size:.82rem;white-space:nowrap}}.metrics{{display:grid;grid-template-columns:repeat(3,1fr);gap:12px;margin:20px 0 24px}}.metric,.toolbar,.case,.command{{background:var(--panel);border:1px solid var(--line);border-radius:14px}}.metric{{padding:17px 19px}}.metric b{{display:block;font-size:1.65rem;letter-spacing:-.04em}}.metric span{{font-size:.83rem;color:var(--muted)}}.toolbar{{padding:14px;display:flex;gap:10px;flex-wrap:wrap;margin-bottom:22px;position:sticky;top:8px;z-index:2;box-shadow:0 8px 24px #0000000b}}input,select{{font:inherit;color:var(--ink);background:var(--bg);border:1px solid var(--line);padding:10px 12px;border-radius:9px}}input{{flex:1;min-width:180px}}select{{min-width:145px}}.case{{margin:0 0 14px;overflow:hidden}}.case-head{{display:flex;justify-content:space-between;gap:16px;padding:18px 20px;border-bottom:1px solid var(--line)}}.sub{{font-size:.85rem}}.scores{{display:flex;gap:16px;align-items:center;color:var(--muted);font-size:.77rem;white-space:nowrap}}.scores b{{display:block;color:var(--ink);font-size:1rem}}.case-body{{padding:18px 20px}}.player{{display:flex;align-items:center;gap:12px;color:var(--muted);font-size:.8rem;margin-bottom:18px}}audio{{width:min(340px,100%);height:38px}}.transcripts{{display:grid;grid-template-columns:1fr 1fr;gap:14px}}.transcripts section,.raw>div,.command-grid section{{min-width:0}}.transcripts section{{background:var(--bg);border-radius:10px;padding:13px 15px}}.transcripts p,.raw p,.command p{{margin:0;overflow-wrap:anywhere}}.diff{{line-height:1.8}}.diff span{{padding:1px 2px;border-radius:3px}}.diff .del{{background:#ffd9dc;color:#861923;text-decoration:line-through}}.diff .ins{{background:#d6f4e7;color:#075b3f}}.diff .sub{{background:#fff0bd;color:#684a00}}@media(prefers-color-scheme:dark){{.diff .del{{background:#5c252c;color:#ffc7cc}}.diff .ins{{background:#194838;color:#b6f5d9}}.diff .sub{{background:#51431c;color:#ffe6a0}}}}details{{margin-top:14px}}summary{{cursor:pointer;color:var(--muted);font-size:.88rem}}.raw{{display:grid;grid-template-columns:1fr 1fr;gap:14px;padding-top:14px}}.raw>div{{border-top:1px solid var(--line);padding-top:10px}}.raw b{{font-size:.78rem;color:var(--muted)}}.chip{{display:inline-block;background:var(--soft);border-radius:999px;padding:2px 9px;margin:4px 4px 0 0;font-size:.8rem}}.chip.missed{{background:#ffe3e5;color:#9c2731}}@media(prefers-color-scheme:dark){{.chip.missed{{background:#51262c;color:#ffc5cb}}}}.section-title{{margin:38px 0 12px}}.command{{padding:17px 19px;margin:0 0 12px}}.command>header{{display:flex;align-items:center;justify-content:space-between;margin-bottom:13px}}.command h3{{margin:0}}.badge{{font-size:.72rem;font-weight:800;letter-spacing:.08em;border-radius:999px;padding:5px 9px}}.pass{{background:#d9f4e9;color:#086243}}.fail{{background:#ffe1e3;color:#9c2731}}.command-grid{{display:grid;grid-template-columns:1fr 1fr 1fr;gap:13px}}pre{{white-space:pre-wrap;overflow-wrap:anywhere;margin:0;font: .85rem/1.5 ui-monospace,monospace;background:var(--bg);padding:10px;border-radius:8px}}.spoken{{border-top:1px solid var(--line);margin-top:16px;padding-top:15px}}.empty{{padding:30px;text-align:center;color:var(--muted);background:var(--panel);border:1px dashed var(--line);border-radius:14px}}.credit{{margin-top:32px;border-top:1px solid var(--line);padding-top:16px;color:var(--muted);font-size:.82rem}}a{{color:var(--accent)}}@media(max-width:700px){{main{{padding:22px 13px 45px}}.hero{{align-items:start;flex-direction:column}}.metrics{{gap:7px}}.metric{{padding:12px}}.metric b{{font-size:1.25rem}}.case-head{{flex-direction:column}}.scores{{justify-content:space-between}}.transcripts,.raw,.command-grid{{grid-template-columns:1fr}}.toolbar{{position:static}}}}
.breakdown{{margin:0 0 20px}}.breakdown summary{{color:var(--accent);font-weight:600}}
table{{width:100%;border-collapse:collapse;margin:12px 0;font-size:14px}}
td,th{{padding:8px;text-align:right;border-bottom:1px solid var(--line)}}
td:first-child,th:first-child{{text-align:left}}tr:nth-child(7) td{{border-top:2px solid var(--muted)}}
.command{{scroll-margin-top:90px}}#commands{{scroll-margin-top:90px}}
.preserve{{white-space:pre-wrap}}</style></head><body><main>
<header class="hero"><div><div class="eyebrow">English dictation · Local evaluation</div><h1>MicDrop · English</h1><p>{len(cases)} reader recordings · <a href="#commands">Command checks</a> · <a href="#safety">Safety {safety_passed}/{len(safety)}</a></p></div><div class="backend">{backend} · {condition}</div></header>
<section class="metrics"><div class="metric"><b>{_metric(result, "wer")}</b><span>Corpus word error rate</span></div><div class="metric"><b>{_metric(result, "key_phrase_recall", "—")}</b><span>Key phrase recall</span></div><div class="metric"><b>{_metric(result, "exact_match_rate")}</b><span>Exact match rate</span></div></section>
<details class="breakdown"><summary>Compare domains and lengths</summary>
<table><thead><tr><th>Group</th><th>Clips</th><th>Word error rate</th><th>Phrases found</th></tr></thead>
<tbody>{"".join(groups)}</tbody></table></details>
<section class="toolbar" aria-label="Filter recordings"><input id="search" type="search" placeholder="Find reader, ID, or key phrase"><select id="domain">{domain_options}</select><select id="length">{length_options}</select><select id="errors"><option value="">All results</option><option value="true">Errors only</option><option value="false">Exact matches</option></select><span id="shown" class="muted" style="align-self:center;padding:0 4px"></span></section>
<section id="cases">{"".join(_case_card(c) for c in cases) or '<div class="empty">No recordings in this report.</div>'}</section>
{title + "".join(_command_card(c) for c in commands) if commands else ""}
<h2 class="section-title" id="safety">Text safety · {safety_passed}/{len(safety)}</h2>
<p>Reported speech, literal phrases, negations and intentional edits. Failures appear first.</p>
{safety_cards}
<footer class="credit">Source recordings and reference text from <a href="https://www.openslr.org/12/">LibriSpeech</a> by Panayotov, Chen, Povey and Khudanpur, licensed under <a href="https://creativecommons.org/licenses/by/4.0/">Creative Commons Attribution 4.0 International (CC BY 4.0)</a>. Selected clips decoded to WAV. The command set is scored separately.</footer>
</main><script>
const cards=[...document.querySelectorAll('.case')];
function tokens(s){{return (s.toLocaleLowerCase().replace(/[’‘ʼ＇]/g,"'").match(/[^\\W_]+(?:'[^\\W_]+)*/gu)||[])}}
function paintDiffs(){{for(const card of cards){{const ref=tokens(card.querySelector('.ref').dataset.text),hyp=tokens(card.querySelector('.hyp').dataset.text);const n=ref.length,m=hyp.length,dp=Array.from({{length:n+1}},()=>Array(m+1).fill(0)),op=Array.from({{length:n+1}},()=>Array(m+1).fill(''));for(let i=1;i<=n;i++){{dp[i][0]=i;op[i][0]='d'}}for(let j=1;j<=m;j++){{dp[0][j]=j;op[0][j]='i'}}for(let i=1;i<=n;i++)for(let j=1;j<=m;j++){{const same=ref[i-1]===hyp[j-1],opts=[[dp[i-1][j-1]+(same?0:1),same?'m':'s'],[dp[i-1][j]+1,'d'],[dp[i][j-1]+1,'i']].sort((a,b)=>a[0]-b[0]);[dp[i][j],op[i][j]]=opts[0]}}let a=[],b=[],i=n,j=m;while(i||j){{const o=op[i][j];if(o==='m'){{a.unshift([ref[--i],'']);b.unshift([hyp[--j],''])}}else if(o==='s'){{a.unshift([ref[--i],'sub']);b.unshift([hyp[--j],'sub'])}}else if(o==='d')a.unshift([ref[--i],'del']);else b.unshift([hyp[--j],'ins'])}}card.querySelector('.ref').innerHTML=a.map(([t,c])=>'<span class="'+c+'">'+escapeHtml(t)+'</span>').join(' ')||'<span class="muted">(empty)</span>';card.querySelector('.hyp').innerHTML=b.map(([t,c])=>'<span class="'+c+'">'+escapeHtml(t)+'</span>').join(' ')||'<span class="muted">(empty)</span>'}}}}
function escapeHtml(s){{return s.replace(/[&<>"']/g,c=>({{'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}}[c]))}}
function filter(){{const q=document.querySelector('#search').value.toLocaleLowerCase(),d=document.querySelector('#domain').value,l=document.querySelector('#length').value,e=document.querySelector('#errors').value;let count=0;for(const c of cards){{const show=(!q||c.dataset.search.includes(q))&&(!d||c.dataset.domain===d)&&(!l||c.dataset.length===l)&&(!e||c.dataset.errors===e);c.hidden=!show;if(show)count++}}document.querySelector('#shown').textContent=count+' of '+cards.length+' shown'}}
paintDiffs();for(const el of document.querySelectorAll('#search,#domain,#length,#errors'))el.addEventListener('input',filter);filter();
</script></body></html>'''
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(content, encoding="utf-8")
