"""beMAIL mock-ups in the EpubForge (Odin) design language.
Writes canvas artboards to design/canvas/project and PNGs to design/png."""
import json, pathlib, sys, html
HERE = pathlib.Path(__file__).parent; sys.path.insert(0, str(HERE))
from icons import ICONS

DARK = dict(dark=True, bg="#0B0E1A", s1="#12172A", bar="#1D2440", tonal="#232B4A", ink="#E9EBF5", mut="#9AA2BE", pri="#8FA2FF", onpri="#0B1452",
  sel="#8FA2FF", onsel="#0B1452", out="rgba(154,168,216,.16)", line="#6A7290", acc="#F4B43A", onacc="#2B1A00", good="#5BD69B", err="#FF8A7A", desk="#05070F", fab="#8FA2FF", onfab="#0B1452")
LIGHT = dict(dark=False, bg="#F3F4F9", s1="#FFFFFF", bar="#FFFFFF", tonal="#E6E8F2", ink="#151A2E", mut="#555B72", pri="#3F51B5", onpri="#FFFFFF",
  sel="#151A2E", onsel="#FFFFFF", out="rgba(21,26,46,.08)", line="#747A92", acc="#8A5A00", onacc="#FFFFFF", good="#187346", err="#B3261E", desk="#DADCE6", fab="#DDE1FF", onfab="#001257")

def ic(n, size=24, color="currentColor"):
    g = ""
    for d, s, e, k in ICONS[n]:
        op = ' opacity=".42"' if s else ""
        g += (f'<path d="{d}" fill="none" stroke="currentColor" stroke-width="{k}" stroke-linecap="round" stroke-linejoin="round"{op}></path>' if k
              else f'<path d="{d}" fill="currentColor"{op}{" fill-rule=evenodd".replace("evenodd", chr(34)+"evenodd"+chr(34)) if e else ""}></path>')
    return f'<svg aria-hidden="true" width="{size}" height="{size}" viewBox="0 0 24 24" style="color: {color}; flex: none; display: block">{g}</svg>'
def ln(p, size=24, w=2.2, color="currentColor"):
    return f'<svg aria-hidden="true" width="{size}" height="{size}" viewBox="0 0 24 24" fill="none" stroke="{color}" stroke-width="{w}" stroke-linecap="round" stroke-linejoin="round" style="flex: none; display: block"><path d="{p}"></path></svg>'
BACK="M19 12H5M11 6l-6 6 6 6"; CHEV="M9 6l6 6-6 6"; DOWN="M6 9l6 6 6-6"; X="M6 6l12 12M18 6L6 18"; CHECK="M5 12.5l4.5 4.5L19 7.5"
SEARCH="M4.500 11a6.500 6.500 0 1 0 13 0a6.500 6.500 0 1 0-13 0M16 16l4.500 4.500"; FILTER="M4 7h16M7 12h10M10 17h4"

def edge(T): return ("box-shadow: 0 0 0 1px %s, inset 0 1px 0 rgba(255,255,255,.07), 0 10px 24px rgba(0,0,0,.4)" % T["out"]) if T["dark"] else "box-shadow: 0 0 0 1px rgba(21,26,46,.06), 0 2px 4px rgba(21,26,46,.05), 0 10px 26px rgba(21,26,46,.08)"
def lift(T): return "box-shadow: 0 12px 30px rgba(0,0,0,.45)" if T["dark"] else "box-shadow: 0 10px 28px rgba(21,26,46,.14)"
def card(T, inner, extra=""): return f'<div style="background: {T["s1"]}; border-radius: 24px; {edge(T)}; {extra}">{inner}</div>'
def rule(T, inset=16): return f'<div style="height: 1px; flex: none; background: {T["out"]}; margin: 0 {inset}px"></div>'
def rnd(T, inner, label, size=52, bg=None, color=None, href=None):
    st = f'width: {size}px; height: {size}px; border: 0; padding: 0; border-radius: 99px; background: {bg or T["bg"]}; color: {color or T["ink"]}; display: grid; place-items: center; flex: none'
    return f'<a href="{href}" aria-label="{label}" style="{st}">{inner}</a>' if href else f'<button type="button" aria-label="{label}" style="{st}">{inner}</button>'
def btn(T, label, icon=None, kind="tonal", h=48, extra="", href=None, fs=15):
    c = dict(pri=f'background: {T["pri"]}; color: {T["onpri"]}', tonal=f'background: {T["tonal"]}; color: {T["ink"]}',
             line=f'background: transparent; color: {T["ink"]}; box-shadow: inset 0 0 0 1px {T["line"]}', acc=f'background: {T["acc"]}; color: {T["onacc"]}')[kind]
    st = f'height: {h}px; box-sizing: border-box; border: 0; padding: 0 18px; border-radius: 99px; display: flex; align-items: center; justify-content: center; gap: 8px; font: 600 {fs}px Outfit, sans-serif; white-space: nowrap; {c}; {extra}'
    i = ic(icon, 22) if icon else ""
    return f'<a href="{href}" style="{st}">{i}{label}</a>' if href else f'<button type="button" style="{st}">{i}{label}</button>'
def chip(T, t, on=False, h=38):
    st = f'background: {T["sel"]}; color: {T["onsel"]}' if on else f'background: {T["tonal"]}; color: {T["ink"]}; box-shadow: inset 0 0 0 1px {T["line"]}'
    return f'<button type="button" style="height: {h}px; border: 0; padding: 0 14px; border-radius: 99px; font: 600 14px Outfit, sans-serif; white-space: nowrap; {st}">{t}</button>'
def tag(t, c, bg=None): return f'<span style="height: 24px; padding: 0 10px; border-radius: 99px; background: {bg or c+"26"}; color: {c}; font-size: 12px; font-weight: 600; display: inline-flex; align-items: center; white-space: nowrap; flex: none">{t}</span>'
def over(T, t, pad="14px 20px 8px"): return f'<div style="font-size: 11px; font-weight: 600; letter-spacing: 1px; text-transform: uppercase; color: {T["mut"]}; padding: {pad}">{t}</div>'
def brand(T, size=52): return f'<div style="width: {size}px; height: {size}px; border-radius: 99px; background: {T["pri"]}29; display: grid; place-items: center; flex: none">{ic("Mail", round(size*.54), T["pri"])}</div>'
def pill(T, title, sub, left, right, h1=True, extra=""):
    s = f'<div style="font-size: 12px; color: {T["mut"]}; margin-top: 1px; white-space: nowrap">{sub}</div>' if sub else ""
    tg = "h1" if h1 else "div"
    return f'<div style="height: 68px; flex: none; box-sizing: border-box; padding: 8px; border-radius: 99px; background: {T["bar"]}; {lift(T)}; display: flex; align-items: center; gap: 8px; {extra}">{left}<div style="flex: 1; min-width: 0; text-align: center"><{tg} style="margin: 0; font-size: 18px; line-height: 23px; font-weight: 600; color: {T["ink"]}; white-space: nowrap; overflow: hidden; text-overflow: ellipsis">{title}</{tg}>{s}</div>{right}</div>'

MARK = '''<svg role="img" aria-label="beMAIL logo" width="{s}" height="{s}" viewBox="0 0 96 96" style="flex: none; display: block"><rect width="96" height="96" rx="26" fill="#3F51B5"></rect><g transform="rotate(-6 48 50)"><rect x="29" y="19" width="44" height="42" rx="4" fill="#FF6B35" transform="rotate(11 50 40)"></rect><rect x="26" y="20" width="44" height="42" rx="4" fill="#FFF4DC"></rect><rect x="19" y="37" width="58" height="40" rx="7" fill="#151A2E"></rect><path d="M21 40l24 19a5 5 0 0 0 6 0l24-19" fill="none" stroke="#3F51B5" stroke-width="3" stroke-linecap="round"></path><path d="M48 46c1.600 7 5.400 10.800 12.500 12.500-7.100 1.700-10.900 5.500-12.500 12.500-1.600-7-5.400-10.800-12.500-12.500 7.100-1.700 10.900-5.500 12.500-12.500z" fill="#F4B43A"></path></g></svg>'''
def mark(s): return MARK.replace("{s}", str(s))

# sender, initials, colour, subject, preview, time, unread, attachment, star, account
M = [("Achieng Otieno","AO","#5B3FA8","Venue photos for Saturday","Here are the shots from this morning. The garden side gets the best light after four.","17:42",1,1,0,"Personal"),
 ("Daniel Mwangi","DM","#14606B","Budget review moved to Thursday","Same room, 10:00. Please bring the revised figures for the second quarter.","16:20",1,0,0,"Work"),
 ("Harbour Books","HB","#8A2D3B","Your order is ready to collect","We are holding it at the front desk until Friday evening.","14:05",0,0,0,"Personal"),
 ("Leila Hassan","LH","#3E5A2A","Re: Draft contract, section 4","Marked up the two clauses we talked about. The rest reads well to me.","11:38",0,1,1,"Work"),
 ("Tomás Rivera","TR","#2B3A67","Translations for the spring guide","Spanish and Portuguese are done. French will follow on Wednesday.","Sun",0,1,0,"Work"),
 ("Northline Rail","NR","#4A2E1F","Receipt for trip 4471","Thank you for travelling with us. Your receipt is attached.","Sun",0,1,0,"Old mailbox"),
 ("Wanjiru Kamau","WK","#5C2450","Choir rehearsal times","We start half an hour earlier this week, so 17:30 at the hall.","Sat",0,0,1,"Personal"),
 ("Print Room","PR","#1F3B57","Proofs are ready","Two versions attached. Tell us which stock you prefer.","Sat",0,1,0,"Work")]
M2 = [("Samuel Kiprono","SK","#14606B","Lift maintenance on Friday","The east lift is out from 09:00 to 13:00.","Fri",0,0,0,"Work"),
 ("Garden Club","GC","#3E5A2A","Seed swap, bring a friend","Tables open at ten. Tea and cake as usual.","Fri",0,0,0,"Personal"),
 ("Ines Duarte","ID","#5B3FA8","Notes from the workshop","Attached, with the photos of the boards.","Thu",0,1,0,"Studio"),
 ("City Library","CL","#1F3B57","Two loans due soon","You can renew both online until Sunday.","Thu",0,0,0,"Personal"),
 ("Peter Njoroge","PN","#8A2D3B","Re: Van for the weekend","Yes, it is free. Keys are with the front desk.","Wed",0,0,1,"Work"),
 ("Studio Nine","SN","#4A2E1F","Colour samples are in","Come by any afternoon to pick one.","Wed",0,0,0,"Studio")]
def avatar(i, c, s=46): return f'<div aria-hidden="true" style="width: {s}px; height: {s}px; border-radius: 99px; background: {c}; color: #FFFFFF; display: grid; place-items: center; font-size: {round(s*.33)}px; font-weight: 600; flex: none">{i}</div>'
ELL = "white-space: nowrap; overflow: hidden; text-overflow: ellipsis"
def row(T, m, href=None, on=False, acct=True):
    n,i,c,sub,pre,t,un,at,st,ac = m
    dot = f'<span aria-label="Unread" role="img" style="width: 8px; height: 8px; border-radius: 99px; background: {T["pri"]}; flex: none"></span>' if un else ""
    marks = (ic("Clip",16,T["mut"]) if at else "") + (f'<svg role="img" aria-label="Starred" width="16" height="16" viewBox="0 0 24 24" style="flex: none"><path d="M12 2.500l3 6.200 6.700.9-4.900 4.700 1.200 6.700-6-3.300-6 3.300 1.200-6.700-4.900-4.700 6.700-.9z" fill="{T["acc"]}"></path></svg>' if st else "")
    bg = f'background: {T["pri"]}{"26" if T["dark"] else "1A"}; border-radius: 18px; ' if on else ""
    inner = f'''{avatar(i,c)}<div style="flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px">
<div style="display: flex; align-items: center; gap: 7px">{dot}<span style="flex: 1; min-width: 0; font-size: 15px; font-weight: {600 if un else 500}; color: {T["ink"]}; {ELL}">{n}</span><span style="font-size: 12px; font-weight: {600 if un else 400}; color: {T["pri"] if un else T["mut"]}">{t}</span></div>
<div style="font-size: 14px; font-weight: {600 if un else 400}; color: {T["ink"]}; {ELL}">{sub}</div>
<div style="display: flex; align-items: center; gap: 6px"><span style="flex: 1; min-width: 0; font-size: 13px; color: {T["mut"]}; {ELL}">{pre}</span>{marks}</div></div>'''
    st_ = f'display: flex; align-items: center; gap: 12px; padding: 11px 12px; margin: 0 4px; {bg}'
    return f'<a href="{href}" style="{st_}; color: inherit">{inner}</a>' if href else f'<div style="{st_}">{inner}</div>'
def rows(T, ms, first=None, on=None):
    return "".join((rule(T) if k else "") + row(T, m, first if (k == 0 and first) else None, on == k) for k, m in enumerate(ms))

TABS = [("Inbox","Main.dc.html"),("Star",None),("Folder",None),("Accounts","Accounts.dc.html"),("More",None)]
NAMES = {"Inbox":"Inbox","Star":"Starred","Folder":"Folders","Accounts":"Accounts","More":"More"}
def nav(T, sel):
    out = ""
    for i, href in TABS:
        on = i == sel
        st = (f'height: 52px; padding: 0 14px; border-radius: 99px; background: {T["sel"]}; color: {T["onsel"]}; display: flex; align-items: center; gap: 7px; font: 600 14px Outfit, sans-serif' if on
              else f'height: 52px; width: 48px; padding: 0; background: transparent; color: {T["mut"]}; display: grid; place-items: center')
        body = ic(i, 28) + (NAMES[i] if on else "")
        out += f'<a href="{href}" aria-label="{NAMES[i]}" style="{st}">{body}</a>' if (href and not on and T["dark"]) else f'<button type="button" aria-label="{NAMES[i]}" style="border: 0; {st}">{body}</button>'
    return f'<div style="position: absolute; left: 12px; right: 12px; bottom: 18px; height: 68px; box-sizing: border-box; padding: 8px 10px 8px 8px; border-radius: 99px; background: {T["bar"]}; {lift(T)}; display: flex; align-items: center; justify-content: space-between">{out}</div>'
def fab(T, label, icon, href):
    st = f'position: absolute; right: 20px; bottom: 102px; height: 56px; padding: 0 20px 0 16px; border-radius: 20px; border: 0; background: {T["fab"]}; color: {T["onfab"]}; display: flex; align-items: center; gap: 10px; font: 600 15px Outfit, sans-serif; {lift(T)}'
    return f'<a href="{href}" style="{st}">{ic(icon)}{label}</a>' if href else f'<button type="button" style="{st}">{ic(icon)}{label}</button>'
def scroller(T, bar, content, still=0):
    """Phone screen whose top pill slides away on scroll down and returns on scroll up. still = frozen, bar hidden, scrolled by that many px."""
    scrim = f'<div aria-hidden="true" style="position: absolute; left: 0; right: 0; top: 0; height: 40px; background: linear-gradient({T["bg"]} 55%, {T["bg"]}00); pointer-events: none"></div>'
    if still: return f'<div style="position: absolute; inset: 0; overflow: hidden"><div style="transform: translateY(-{still}px); padding: 112px 0 110px">{content}</div></div>{scrim}'
    return f'<div class="sc" onScroll="{{{{ onScroll }}}}" style="position: absolute; inset: 0; overflow-y: auto; padding: 112px 0 110px; box-sizing: border-box">{content}</div>{scrim}<div class="bar" style="position: absolute; left: 16px; right: 16px; top: 36px; transform: {{{{ barMove }}}}; opacity: {{{{ barFade }}}}; visibility: {{{{ barShow }}}}">{bar}</div>'
def phone(T, body): return f'<div style="width: 390px; height: 844px; box-sizing: border-box; padding-top: 26px; background: {T["bg"]}; color: {T["ink"]}; font-family: Outfit, sans-serif; position: relative; overflow: hidden">{body}</div>'
def top(T, *a, **k): return f'<div style="padding: 10px 16px 8px">{pill(T,*a,**k)}</div>'

def scene(k, w="100%", h=96):
    sky, hill, near, sun = [("#F2C14E","#5B3FA8","#2B1F5C","#FFF4DC"),("#7FD1C4","#14606B","#0C3A42","#FFF4DC"),("#E0864A","#8A2D3B","#431420","#FFE3B0")][k]
    alt = ["Garden at sunset","Lakeside lawn","Terrace in the evening"][k]
    return f'<svg role="img" aria-label="{alt}" viewBox="0 0 160 120" preserveAspectRatio="xMidYMid slice" style="width: {w}; height: {h}px; border-radius: 16px; display: block"><rect width="160" height="120" fill="{sky}"></rect><circle cx="{[112,44,82][k]}" cy="42" r="15" fill="{sun}"></circle><path d="M0 74C30 52 62 58 90 70s48 8 70-6v56H0z" fill="{hill}"></path><path d="M0 98c40-14 90-10 160 2v20H0z" fill="{near}"></path><path d="M{[34,96,30][k]} 94v-18l16-13 16 13v18z" fill="{sun}" opacity=".9"></path></svg>'

def inbox(T, still=0):
    D = T["dark"] and not still
    bar_ = pill(T, "All inboxes", "4 accounts · 2 unread", brand(T), rnd(T, ln(SEARCH), "Search mail"))
    b = f'<div style="display: flex; gap: 8px; padding: 6px 16px 0">{chip(T,"All",True)}{chip(T,"Unread")}{chip(T,"Work")}{chip(T,"Personal")}</div>'
    b += over(T,"Today") + f'<div style="padding: 0 16px">{card(T, rows(T, M[:4], "Message.dc.html" if D else None), "padding: 4px 0")}</div>'
    b += over(T,"Earlier") + f'<div style="padding: 0 16px">{card(T, rows(T, M[4:]+M2), "padding: 4px 0")}</div>'
    return phone(T, scroller(T, bar_, b, still) + fab(T, "Compose", "Compose", None) + nav(T, "Inbox"))
def para(T, fs=16): 
    p = f'margin: 0; font-size: {fs}px; line-height: 1.5; color: {T["ink"]}'
    return f'<p style="{p}">Hi,</p><p style="{p}">Here are the shots from this morning. The garden side gets the best light after four, so I would set the tables there and keep the terrace for music.</p><p style="{p}">The floor plan is attached too. Can you confirm the headcount by Wednesday?</p><p style="{p}">Achieng</p>'
def filerow(T, name="Floor plan.pdf", size="1.2 MB", draft=False):
    act = rnd(T, ln(X,20,2.2,T["mut"]), "Remove "+name, 44, T["tonal"]) if draft else rnd(T, ic("Downloads",20,T["pri"]), "Download "+name, 44, T["pri"]+"24")
    return f'<div style="display: flex; align-items: center; gap: 12px"><div style="width: 46px; height: 46px; border-radius: 99px; background: {T["pri"]}24; display: grid; place-items: center; flex: none">{ic("Options",24,T["pri"])}</div><div style="flex: 1; min-width: 0"><div style="font-size: 15px; font-weight: 600">{name}</div><div style="font-size: 12px; color: {T["mut"]}; margin-top: 1px">{size}</div></div>{act}</div>'
def message(T):
    m = M[0]
    bar_ = pill(T, m[3], "Personal · Inbox", rnd(T, ln(BACK), "Back to inbox", href="Main.dc.html"), rnd(T, ic("Archive"), "Archive"))
    head = f'<div style="display: flex; align-items: center; gap: 12px">{avatar(m[1],m[2],48)}<div style="flex: 1; min-width: 0"><div style="font-size: 16px; font-weight: 600">{m[0]}</div><div style="font-size: 13px; color: {T["mut"]}">to you and 2 others · 17:42</div></div>{rnd(T, ic("Star",24,T["mut"]), "Star", 44, "transparent")}</div>'
    b = f'<div style="padding: 6px 16px 0">{card(T, head + f"<div style={chr(34)}display: flex; flex-direction: column; gap: 12px{chr(34)}>{para(T)}</div>", "padding: 16px; display: flex; flex-direction: column; gap: 16px")}</div>'
    g = f'<div style="display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 8px">{scene(0)}{scene(1)}{scene(2)}</div>'
    b += over(T,"4 attachments · 6.8 MB") + f'<div style="padding: 0 16px">{card(T, g + filerow(T), "padding: 12px; display: flex; flex-direction: column; gap: 12px")}</div>'
    older = [("Leila Hassan","LH","#3E5A2A","I can bring the speakers","Two of them, and the long cable.","Sun",0,0,0,""),("Wanjiru Kamau","WK","#5C2450","Saturday works for everyone","Shall we say doors at three?","Sat",0,0,0,""),("Achieng Otieno","AO","#5B3FA8","Finding a venue","I have two places in mind, both close by.","Fri",0,0,0,"")]
    b += over(T,"Earlier in this conversation") + f'<div style="padding: 0 16px">{card(T, rows(T, older), "padding: 4px 0")}</div>'
    acts = f'<div style="position: absolute; left: 12px; right: 12px; bottom: 18px; height: 68px; box-sizing: border-box; padding: 8px; border-radius: 99px; background: {T["bar"]}; {lift(T)}; display: flex; align-items: center; gap: 6px">{btn(T,"Reply","Reply","pri",52,"flex: 1","Compose.dc.html")}{rnd(T, ic("Forward"),"Forward")}{rnd(T, ic("Folder"),"Move to folder")}{rnd(T, ic("Trash",24,T["err"]),"Delete")}</div>'
    return phone(T, scroller(T, bar_, b) + acts)
def compose_fields(T, pad=16, desk=False):
    def f(l, v, r=""): return f'<div style="display: flex; align-items: center; gap: 10px; min-height: 52px; padding: 0 {pad}px"><span style="font-size: 13px; color: {T["mut"]}; width: 52px; flex: none">{l}</span><div style="flex: 1; min-width: 0; display: flex; align-items: center; gap: 6px; font-size: 15px">{v}</div>{r}</div>'
    to = f'<span style="height: 34px; padding: 0 12px 0 4px; border-radius: 99px; background: {T["tonal"]}; display: inline-flex; align-items: center; gap: 8px; font-size: 14px; font-weight: 500; white-space: nowrap">{avatar("AO","#5B3FA8",26)}Achieng Otieno</span>'
    return f("From", f'<span style="{ELL}">personal@example.com</span>', ln(DOWN,20,2.2,T["mut"])) + rule(T,pad) + f("To", to, f'<span style="font-size: 13px; font-weight: 600; color: {T["pri"]}; white-space: nowrap">Cc Bcc</span>') + rule(T,pad) + f("Subject", '<span style="font-weight: 600">Re: Venue photos for Saturday</span>')
def body_text(T, fs=16):
    p = f'margin: 0; font-size: {fs}px; line-height: 1.5'
    return f'<p style="{p}">Hi Achieng,</p><p style="{p}">These are lovely. Garden for the tables, terrace for music. We are 46 people as of today.</p><p style="{p}">I will send the final list on Wednesday morning.<span style="display: inline-block; width: 2px; height: 1.1em; background: {T["pri"]}; vertical-align: -3px; margin-left: 2px"></span></p>'
def quote(T): return f'<div style="border-radius: 16px; background: {T["tonal"]}; padding: 12px 14px; font-size: 13px; line-height: 1.45; color: {T["mut"] if not T["dark"] else "#B4BBD3"}"><b style="font-weight: 600; color: {T["ink"]}">Achieng, 17:42</b><br>Here are the shots from this morning. The garden side gets the best light after four…</div>'
def compose(T):
    b = top(T, "Reply", "Draft saved", rnd(T, ln(X), "Close draft", href="Message.dc.html"), rnd(T, ic("Send",26), "Send", bg=T["pri"], color=T["onpri"]))
    b += f'<div style="padding: 6px 16px 0">{card(T, compose_fields(T), "padding: 4px 0")}</div>'
    b += f'<div style="padding: 12px 16px 0">{card(T, body_text(T)+quote(T), "padding: 16px; display: flex; flex-direction: column; gap: 12px; min-height: 444px; box-sizing: border-box")}</div>'
    b += f'<div style="position: absolute; left: 12px; right: 12px; bottom: 18px; height: 68px; box-sizing: border-box; padding: 8px; border-radius: 99px; background: {T["bar"]}; {lift(T)}; display: flex; align-items: center; justify-content: space-between">{tools(T,52)}</div>'
    return phone(T, b)
def tools(T, s): 
    g = lambda t, l, st="": rnd(T, f'<span style="font: 600 19px Outfit, sans-serif; {st}">{t}</span>', l, s, "transparent")
    return rnd(T, ic("Clip",24), "Attach a file", s) + g("B","Bold","font-weight: 800") + g("I","Italic","font-style: italic") + g("U","Underline","text-decoration: underline") + rnd(T, ln("M9 7h11M9 12h11M9 17h11M4.500 7h.01M4.500 12h.01M4.500 17h.01"), "Bulleted list", s, "transparent") + rnd(T, ic("Trash",24,T["err"]), "Discard draft", s, "transparent")

def seg(T, sel):
    def s(n, d): 
        on = n == sel
        return f'<button type="button" aria-pressed="{"true" if on else "false"}" style="flex: 1; height: 64px; border: 0; border-radius: 99px; background: {T["sel"] if on else "transparent"}; color: {T["onsel"] if on else T["ink"]}; font: 600 16px Outfit, sans-serif; line-height: 1.2">{n}<br><span style="font-size: 12px; font-weight: 500; color: {T["onsel"] if on else T["mut"]}">{d}</span></button>'
    return f'<div style="display: flex; padding: 6px; border-radius: 99px; background: {T["bar"]}; {edge(T)}">{s("IMAP","Synced everywhere")}{s("POP3","Kept on this device")}</div>'
_id = 0
def field(T, label, val, extra="flex: 1", typ="text"):
    global _id; _id += 1
    return f'<div style="{extra}; min-width: 0; display: flex; flex-direction: column; gap: 5px"><label for="f{_id}" style="font-size: 12px; font-weight: 500; color: {T["mut"]}; padding-left: 4px">{label}</label><input id="f{_id}" type="{typ}" value="{val}" style="width: 100%; height: 50px; box-sizing: border-box; border: 1px solid {T["line"]}; border-radius: 18px; background: {T["bg"]}; color: {T["ink"]}; padding: 0 14px; font: 500 15px Outfit, sans-serif"></div>'
def found(T): return f'<div style="display: flex; align-items: center; gap: 10px; font-size: 13px; color: {T["good"]}; font-weight: 500">{ln(CHECK,20,2.4)}Server settings found for example.org</div>'
def fr(*a): return f'<div style="display: flex; gap: 10px">{"".join(a)}</div>'
def addacct(T):
    b = top(T, "Other account", None, rnd(T, ln(BACK), "Back", href="AddProvider.dc.html"), rnd(T, ic("About"), "Help"))
    b += f'<div style="padding: 6px 16px 0">{seg(T,"IMAP")}</div>'
    a = field(T,"Email address","hello@example.org",typ="email") + field(T,"Password","samplesample",typ="password") + found(T)
    b += f'<div style="padding: 14px 16px 0">{card(T, a, "padding: 16px; display: flex; flex-direction: column; gap: 12px")}</div>'
    s = fr(field(T,"Incoming (IMAP)","imap.example.org"), field(T,"Port","993","width: 84px; flex: none")) + fr(field(T,"Outgoing (SMTP)","smtp.example.org"), field(T,"Port","465","width: 84px; flex: none"))
    s += f'<div style="display: flex; align-items: center; gap: 12px"><div style="width: 46px; height: 46px; border-radius: 99px; background: {T["pri"]}24; display: grid; place-items: center">{ic("Lock",24,T["pri"])}</div><div style="flex: 1"><div style="font-size: 15px; font-weight: 600">Encryption</div><div style="font-size: 13px; color: {T["mut"]}">SSL/TLS on both servers</div></div>{ln(CHEV,22,2.2,T["mut"])}</div>'
    b += f'<div style="padding: 12px 16px 0">{card(T, s, "padding: 16px; display: flex; flex-direction: column; gap: 12px")}</div>'
    b += f'<div style="position: absolute; left: 16px; right: 16px; bottom: 28px; display: flex; flex-direction: column; gap: 4px">{btn(T,"Test and connect","Check","pri",56,"",None,16)}</div>'
    return phone(T, b)

def acct_row(T, icon, name, mail, kind, stat, col=None):
    c = col or T["pri"]
    return f'<div style="display: flex; align-items: center; gap: 14px; padding: 13px 16px"><div style="width: 46px; height: 46px; border-radius: 99px; background: {c}24; display: grid; place-items: center; flex: none">{ic(icon,24,c)}</div><div style="flex: 1; min-width: 0"><div style="display: flex; align-items: center; gap: 8px; font-size: 16px; font-weight: 600">{name}{tag(kind,c)}</div><div style="font-size: 13px; color: {T["mut"]}; margin-top: 2px; {ELL}">{mail}</div><div style="font-size: 12px; color: {T["mut"]}; margin-top: 2px">{stat}</div></div>{ln(CHEV,22,2.2,T["mut"])}</div>'
def acct_rows(T, where, stats):
    a = [("Accounts","Personal","personal@example.com","Gmail",None),("Case","Work","work@example.com","Outlook",None),("Compose","Studio","hello@example.org","IMAP",None),("Device","Old mailbox","old@example.net","POP3",T["acc"])]
    return [acct_row(T, i, n, m, k, s, c) for (i,n,m,k,c), s in zip(a, stats)]
def bar(T, pct): return f'<div style="height: 6px; border-radius: 99px; background: {T["tonal"]}"><div style="width: {pct}%; height: 100%; border-radius: 99px; background: {T["pri"]}"></div></div>'
def accounts(T):
    bar_ = pill(T, "Accounts", "Last checked 18:03", brand(T), rnd(T, ic("Sync"), "Check mail now")); b = ""
    ring = f'<svg aria-hidden="true" width="60" height="60" viewBox="0 0 64 64" style="flex: none"><path d="M32 6c4 0 5 3 8 4s6-1 9 2 0 6 1 9 4 4 4 8-3 5-4 8 1 6-2 9-6 0-9 1-4 4-8 4-5-3-8-4-6 1-9-2 0-6-1-9-4-4-4-8 3-5 4-8-1-6 2-9 6 0 9-1 4-4 8-4z" fill="{T["pri"]}"></path></svg>'
    hero = f'<div style="display: flex; align-items: center; gap: 16px">{ring}<div style="flex: 1; min-width: 0"><div style="font-size: 11px; font-weight: 600; letter-spacing: 1px; color: {T["mut"]}">DOWNLOADING OVER POP3</div><div style="font-size: 28px; line-height: 34px; font-weight: 600">118<span style="font-size: 13px; font-weight: 500; color: {T["mut"]}; margin-left: 6px">of 340 messages</span></div></div></div>{bar(T,35)}'
    b += f'<div style="padding: 6px 16px 0">{card(T, hero, "padding: 16px; display: flex; flex-direction: column; gap: 14px")}</div>'
    b += over(T,"Your accounts") + f'<div style="padding: 0 16px">{card(T, rule(T).join(acct_rows(T,"phone",["Up to date · 1 unread","Up to date · 1 unread","Up to date","On this phone · copy left on server"])))}</div>'
    b += over(T,"Storage") + f'<div style="padding: 0 16px">{card(T, f"<div style={chr(34)}display: flex; justify-content: space-between; font-size: 15px; font-weight: 600{chr(34)}><span>Mail on this phone</span><span>412 MB</span></div>"+bar(T,41)+f"<div style={chr(34)}font-size: 13px; color: {T["mut"]}{chr(34)}>Keeps the last 90 days offline</div>", "padding: 16px; display: flex; flex-direction: column; gap: 10px")}</div>'
    return phone(T, scroller(T, bar_, b) + fab(T, "Add account", "Add", "AddProvider.dc.html") + nav(T, "Accounts"))

def letter(T, t, s=46): return f'<div aria-hidden="true" style="width: {s}px; height: {s}px; border-radius: 99px; background: {T["pri"]}24; color: {T["pri"]}; display: grid; place-items: center; font-size: {round(s*.46)}px; font-weight: 700; flex: none">{t}</div>'
def disc(T, icon, c=None, s=46): c = c or T["pri"]; return f'<div style="width: {s}px; height: {s}px; border-radius: 99px; background: {c}24; display: grid; place-items: center; flex: none">{ic(icon, round(s*.52), c)}</div>'
def prov(T, mk, t, d, href=None, note=""):
    inner = f'{mk}<div style="flex: 1; min-width: 0"><div style="font-size: 17px; font-weight: 600">{t}</div><div style="font-size: 13px; line-height: 1.35; color: {T["mut"]}; margin-top: 1px">{d}</div></div>{ln(CHEV,22,2.2,T["mut"])}'
    st = 'display: flex; align-items: center; gap: 14px; padding: 16px'
    return f'<a href="{href}" style="{st}; color: inherit">{inner}</a>' if href else f'<div style="{st}">{inner}</div>'
def add_provider(T):
    b = top(T, "Add account", None, rnd(T, ln(BACK), "Back to accounts", href="Accounts.dc.html"), rnd(T, ic("About"), "Help"))
    b += f'<div style="display: flex; flex-direction: column; align-items: center; gap: 10px; padding: 20px 28px 10px; text-align: center">{mark(76)}<div style="font-size: 24px; line-height: 1.2; font-weight: 600">Where is your mail?</div></div>'
    b += over(T,"Sign in with your browser") + f'<div style="padding: 0 16px">{card(T, prov(T,letter(T,"G"),"Gmail","Gmail and Google Workspace","SignIn.dc.html")+rule(T)+prov(T,letter(T,"O"),"Outlook","Outlook.com, Hotmail, Live and Microsoft 365","SignInOutlook.dc.html"))}</div>'
    b += over(T,"Sign in with a password") + f'<div style="padding: 0 16px">{card(T, prov(T,disc(T,"Cloud"),"Other, IMAP","Synced on every device","AddAccount.dc.html")+rule(T)+prov(T,disc(T,"Device",T["acc"]),"Other, POP3","Downloaded and kept on this phone","AddAccount.dc.html"))}</div>'
    b += f'<div style="display: flex; gap: 10px; align-items: center; padding: 18px 24px 0; font-size: 13px; line-height: 1.4; color: {T["mut"]}">{ic("Lock",20,T["good"])}<span>With Gmail and Outlook, beMAIL never sees your password.</span></div>'
    return phone(T, b)
def perm(T, icon, t, d): return f'<div style="display: flex; align-items: center; gap: 14px; padding: 11px 16px">{disc(T,icon)}<div style="flex: 1"><div style="font-size: 15px; font-weight: 600">{t}</div><div style="font-size: 13px; color: {T["mut"]}">{d}</div></div></div>'
def signin(T, name="Gmail", co="Google"):
    b = top(T, name, None, rnd(T, ln(BACK), "Back", href="AddProvider.dc.html"), rnd(T, ic("About"), "Help"))
    ring = f'<svg aria-hidden="true" width="92" height="92" viewBox="0 0 64 64" style="flex: none"><path d="M32 6c4 0 5 3 8 4s6-1 9 2 0 6 1 9 4 4 4 8-3 5-4 8 1 6-2 9-6 0-9 1-4 4-8 4-5-3-8-4-6 1-9-2 0-6-1-9-4-4-4-8 3-5 4-8-1-6 2-9 6 0 9-1 4-4 8-4z" fill="{T["pri"]}"></path></svg>'
    b += f'<div style="padding: 6px 16px 0">{card(T, f"""<div style="position: relative; width: 92px; height: 92px">{ring}<div style="position: absolute; inset: 0; display: grid; place-items: center">{ic("Globe",40,T["onpri"])}</div></div><div style="font-size: 22px; line-height: 1.2; font-weight: 600">Finish in your browser</div><div style="font-size: 15px; line-height: 1.45; color: {T["mut"]}">Sign in on {co}’s page and approve beMAIL. You will come straight back here.</div>""", "padding: 22px 20px; display: flex; flex-direction: column; align-items: center; gap: 10px; text-align: center")}</div>'
    b += over(T,"What beMAIL asks for") + f'<div style="padding: 0 16px">{card(T, perm(T,"Inbox","Read and organise mail","So your folders stay in sync")+rule(T)+perm(T,"Send","Send mail as you","Only when you press Send")+rule(T)+perm(T,"Accounts","See your email address","To name the account"), "padding: 4px 0")}</div>'
    b += f'<div style="display: flex; gap: 10px; align-items: center; padding: 16px 24px 0; font-size: 13px; line-height: 1.4; color: {T["mut"]}">{ic("Lock",20,T["good"])}<span>Your password stays with {co}. You can remove access there at any time.</span></div>'
    b += f'<div style="position: absolute; left: 16px; right: 16px; bottom: 28px; display: flex; gap: 10px">{btn(T,"Cancel",None,"tonal",56,"padding: 0 24px","AddProvider.dc.html",16)}{btn(T,"Open browser again","Globe","pri",56,"flex: 1",None,16)}</div>'
    return phone(T, b)

# ---------- desktop ----------
def lights(): return '<div aria-hidden="true" style="display: flex; gap: 8px">' + "".join(f'<span style="width: 12px; height: 12px; border-radius: 99px; background: {c}"></span>' for c in ("#FF5F57","#FEBC2E","#28C840")) + '</div>'
def side(T, icon, name, n="", on=False, indent=False):
    st = f'background: {T["sel"]}; color: {T["onsel"]}' if on else f'background: transparent; color: {T["ink"]}'
    c = T["onsel"] if on else T["mut"]
    return f'<button type="button" style="height: 40px; flex: none; border: 0; border-radius: 99px; padding: 0 14px 0 12px; display: flex; align-items: center; gap: 11px; font: {600 if on else 500} 14px Outfit, sans-serif; text-align: left; {st}">{ic(icon,21,c)}<span style="flex: 1">{name}</span><span style="font-size: 12px; font-weight: 600; color: {c}">{n}</span></button>'
def acc_head(T, name, kind, col): return f'<div style="display: flex; align-items: center; gap: 8px; padding: 14px 12px 6px; font-size: 13px; font-weight: 600; color: {T["mut"]}"><span style="flex: 1">{name}</span>{tag(kind,col)}</div>'
def sidebar(T, os="mac", sel=True):
    s = (f'<div style="padding: 6px 8px 14px">{lights()}</div>' if os == "mac" else "") + btn(T,"New message","Compose","pri",48,"flex: none; margin-bottom: 10px")
    s += side(T,"Inbox","All inboxes","2",sel)+side(T,"Star","Starred","2")+side(T,"Draft","Drafts","1")+side(T,"Outbox","Outbox")
    s += acc_head(T,"Personal","Gmail",T["pri"])+side(T,"Mail","Inbox","1")+side(T,"Archive","All mail")
    s += acc_head(T,"Work","Outlook",T["pri"])+side(T,"Mail","Inbox","1")+side(T,"Folder","Contracts")
    s += acc_head(T,"Studio","IMAP",T["pri"])+side(T,"Mail","Inbox")
    s += acc_head(T,"Old mailbox","POP3",T["acc"])+side(T,"Device","On this Mac" if os == "mac" else "On this computer")
    s += f'<div style="flex: 1"></div><div style="display: flex; align-items: center; gap: 10px; padding: 0 10px 4px; font-size: 13px; color: {T["mut"]}">{ic("Sync",20,T["good"])}<span style="flex: 1">Checked 18:03</span>{rnd(T, ic("Settings",20), "Settings", 40, T["tonal"])}</div>'
    return card(T, s, "width: 248px; flex: none; box-sizing: border-box; padding: 14px; display: flex; flex-direction: column; gap: 2px; overflow: hidden")
def listcol(T, title, sub, chips, w=392, n=8):
    s = pill(T, title, sub, brand(T), rnd(T, ln(FILTER), "Filter and sort"))
    s += f'<div style="display: flex; gap: 8px; flex: none">{chips}</div>'
    s += card(T, rows(T, M[:n], on=0), "flex: 1; min-height: 0; overflow: hidden; padding: 4px 0")
    return f'<div style="width: {w}px; flex: none; display: flex; flex-direction: column; gap: 14px; min-height: 0">{s}</div>'
def key(T, t): return f'<span style="font-size: 12px; font-weight: 500; color: {T["onpri"]}; opacity: .85">{t}</span>'
def reader(T, k):
    m = M[0]; g = lambda i,l,c=None: rnd(T, ic(i,24,c or T["ink"]), l)
    acts = f'<div style="height: 68px; flex: none; box-sizing: border-box; padding: 8px; border-radius: 99px; background: {T["bar"]}; {lift(T)}; display: flex; align-items: center; gap: 8px">{btn(T,"Reply"+key(T,k+"R"),"Reply","pri",52,"padding: 0 20px")}{g("Forward","Forward")}<div style="flex: 1"></div>{g("Archive","Archive")}{g("Folder","Move to folder")}{g("Spam","Mark as spam")}{g("Trash","Delete",T["err"])}</div>'
    head = f'<h2 style="margin: 0; font-size: 26px; line-height: 1.2; font-weight: 600">{m[3]}</h2><div style="display: flex; align-items: center; gap: 14px">{avatar(m[1],m[2],52)}<div style="flex: 1; min-width: 0"><div style="font-size: 16px; font-weight: 600">{m[0]}</div><div style="font-size: 13px; color: {T["mut"]}">to you, Wanjiru Kamau and Leila Hassan</div></div>{tag("Personal",T["pri"])}<span style="font-size: 13px; color: {T["mut"]}">Today, 17:42</span></div>'
    atts = f'<div style="display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 12px">{scene(0,h=128)}{scene(1,h=128)}{scene(2,h=128)}</div>'
    c = card(T, head + rule(T,0) + f'<div style="display: flex; flex-direction: column; gap: 14px; max-width: 620px">{para(T,16)}</div><div style="flex: 1"></div>' + atts + filerow(T), "flex: 1; min-height: 0; box-sizing: border-box; padding: 26px 28px; display: flex; flex-direction: column; gap: 18px; overflow: hidden")
    q = f'<div style="height: 64px; flex: none; box-sizing: border-box; padding: 6px 6px 6px 22px; border-radius: 99px; background: {T["bar"]}; {edge(T)}; display: flex; align-items: center; gap: 8px"><span style="flex: 1; font-size: 15px; color: {T["mut"]}">Quick reply to Achieng</span>{rnd(T, ic("Clip",22), "Attach a file", 52, "transparent")}{rnd(T, ic("Send",24), "Send", 52, T["pri"], T["onpri"])}</div>'
    return f'<div style="flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 14px; min-height: 0">{acts}{c}{q}</div>'
def desk(T, inner, r): return f'<div style="width: 1440px; height: 900px; box-sizing: border-box; background: {T["bg"]}; color: {T["ink"]}; font-family: Outfit, sans-serif; position: relative; overflow: hidden; display: flex; flex-direction: column">{inner}</div>'
def maccols(T): 
    ch = chip(T,"All",True)+chip(T,"Unread")+chip(T,"Work")+chip(T,"Personal")
    return f'<div style="flex: 1; min-height: 0; display: flex; gap: 16px; padding: 14px">{sidebar(T)}{listcol(T,"All inboxes","4 accounts · 2 unread",ch)}{reader(T,"⌘")}</div>'
def mac(T): return desk(T, maccols(T), 0)
def mac_compose(T):
    w = f'<div style="position: absolute; left: 0; top: 0; width: 1440px; height: 900px; background: rgba(21,26,46,.34)"></div>'
    t = f'<div style="display: flex; align-items: center; gap: 14px; padding: 14px 14px 10px 20px">{lights()}<div style="flex: 1; text-align: center"><div style="font-size: 17px; font-weight: 600">Reply</div><div style="font-size: 12px; color: {T["mut"]}">Draft saved</div></div>{btn(T,"Send"+key(T,"⌘↩"),"Send","pri",48)}</div>'
    inner = t + f'<div style="padding: 0 16px">{card(T, compose_fields(T,18), "padding: 2px 0")}</div>'
    inner += f'<div style="flex: 1; min-height: 0; padding: 14px 16px; display: flex">{card(T, body_text(T)+quote(T)+"<div style=\"flex: 1\"></div>"+filerow(T,"Guest list.xlsx","38 KB",True), "flex: 1; padding: 20px; display: flex; flex-direction: column; gap: 14px; box-sizing: border-box")}</div>'
    inner += f'<div style="margin: 0 16px 16px; height: 60px; box-sizing: border-box; padding: 6px; border-radius: 99px; background: {T["bar"]}; {edge(T)}; display: flex; align-items: center; gap: 6px">{tools(T,48)}</div>'
    w += f'<div style="position: absolute; left: 370px; top: 76px; width: 700px; height: 748px; border-radius: 28px; background: {T["bg"]}; box-shadow: 0 0 0 1px rgba(21,26,46,.12), 0 40px 90px rgba(21,26,46,.38); display: flex; flex-direction: column; overflow: hidden">{inner}</div>'
    return desk(T, maccols(T) + w, 0)

def gnome(T):
    b = lambda p,l: f'<button type="button" aria-label="{l}" style="width: 44px; height: 44px; border: 0; padding: 0; background: transparent; color: {T["ink"]}; display: grid; place-items: center"><span style="width: 28px; height: 28px; border-radius: 99px; background: {T["tonal"]}; display: grid; place-items: center">{ln(p,14,2.2)}</span></button>'
    return f'<div style="display: flex; padding-right: 14px">{b("M5 17h14","Minimise")}{b("M6 6h12v12H6z","Maximise")}{b(X,"Close")}</div>'
def caption(T):
    b = lambda p,l: f'<button type="button" aria-label="{l}" style="width: 46px; height: 48px; border: 0; background: transparent; color: {T["ink"]}; display: grid; place-items: center">{ln(p,16,1.6)}</button>'
    return f'<div style="display: flex">{b("M4 12h16","Minimise")}{b("M5 5h14v14H5z","Maximise")}{b("M5 5l14 14M19 5L5 19","Close")}</div>'
def titlebar(T, controls=caption): return f'<div style="height: 60px; flex: none; display: flex; align-items: center; padding-left: 20px"><div style="flex: 1; display: flex; align-items: center; gap: 12px; font-size: 15px; font-weight: 600">{mark(30)}beMAIL</div><div style="width: 460px; height: 44px; box-sizing: border-box; border-radius: 99px; background: {T["s1"]}; {edge(T)}; display: flex; align-items: center; gap: 10px; padding: 0 16px; font-size: 14px; color: {T["mut"]}">{ln(SEARCH,20)}<span style="flex: 1">Search all mail</span><span style="font-size: 12px; font-weight: 600">Ctrl+K</span></div><div style="flex: 1; display: flex; justify-content: flex-end">{controls(T)}</div></div>'
def rail(T, sel):
    def r(i, n, badge=""):
        on = i == sel
        return f'<button type="button" style="width: 72px; height: 64px; border: 0; padding: 0; border-radius: 26px; background: {T["sel"] if on else "transparent"}; color: {T["onsel"] if on else T["mut"]}; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 3px; font: 600 12px Outfit, sans-serif">{ic(i,26)}{n}</button>'
    s = rnd(T, ic("Compose",28), "New message", 72, T["fab"], T["onfab"]).replace("border-radius: 99px","border-radius: 26px") + '<div style="height: 8px"></div>'
    s += r("Inbox","Inbox")+r("Star","Starred")+r("Folder","Folders")+r("Accounts","Accounts")+'<div style="flex: 1"></div>'+r("Sync","Sync")+r("Settings","Settings")
    return f'<div style="width: 88px; flex: none; box-sizing: border-box; padding: 8px; border-radius: 34px; background: {T["bar"]}; {lift(T)}; display: flex; flex-direction: column; gap: 4px">{s}</div>'
def win(T):
    ch = chip(T,"All",True)+chip(T,"Unread")+chip(T,"Work")+chip(T,"Personal")+chip(T,"Old")
    return desk(T, titlebar(T) + f'<div style="flex: 1; min-height: 0; display: flex; gap: 16px; padding: 4px 16px 16px">{rail(T,"Inbox")}{listcol(T,"All inboxes","4 accounts · 2 unread",ch,430)}{reader(T,"Ctrl+")}</div>', 0)

def linux(T):
    ch = chip(T,"All",True)+chip(T,"Unread")+chip(T,"Work")+chip(T,"Personal")
    return desk(T, titlebar(T, gnome) + f'<div style="flex: 1; min-height: 0; display: flex; gap: 16px; padding: 4px 16px 16px">{sidebar(T,"linux")}{listcol(T,"All inboxes","4 accounts · 2 unread",ch)}{reader(T,"Ctrl+")}</div>', 0)
def linux_add(T):
    big = lambda mk,t,d,tg,c: card(T, f'<div style="display: flex; align-items: center; justify-content: space-between">{mk}{tag(tg,c)}</div><div><div style="font-size: 20px; font-weight: 600">{t}</div><div style="font-size: 14px; line-height: 1.4; color: {T["mut"]}; margin-top: 2px">{d}</div></div>', "padding: 22px; display: flex; flex-direction: column; gap: 18px")
    g = big(letter(T,"G",60),"Gmail","Gmail and Google Workspace","Browser sign-in",T["pri"])+big(letter(T,"O",60),"Outlook","Outlook.com, Hotmail, Live and Microsoft 365","Browser sign-in",T["pri"])+big(disc(T,"Cloud",None,60),"Other, IMAP","Synced on every device","Password",T["mut"])+big(disc(T,"Device",T["acc"],60),"Other, POP3","Downloaded and kept on this computer","Password",T["mut"])
    step = lambda n,t,d: f'<div style="flex: 1; display: flex; gap: 14px"><div style="width: 34px; height: 34px; border-radius: 99px; background: {T["sel"]}; color: {T["onsel"]}; display: grid; place-items: center; font-size: 15px; font-weight: 600; flex: none">{n}</div><div><div style="font-size: 15px; font-weight: 600">{t}</div><div style="font-size: 13px; line-height: 1.4; color: {T["mut"]}; margin-top: 2px">{d}</div></div></div>'
    how = card(T, f'<div style="font-size: 18px; font-weight: 600">Gmail and Outlook sign-in</div><div style="display: flex; gap: 24px">{step(1,"Your browser opens","On Google’s or Microsoft’s own page")}{step(2,"You approve beMAIL","To read, organise and send your mail")}{step(3,"You come back here","Your folders start to sync")}</div><div style="display: flex; align-items: center; gap: 10px; font-size: 13px; font-weight: 500; color: {T["good"]}">{ic("Lock",20)}beMAIL never sees your password</div>', "padding: 24px; display: flex; flex-direction: column; gap: 18px")
    main = f'<div style="flex: 1; min-width: 0; display: flex; justify-content: center"><div style="width: 900px; display: flex; flex-direction: column; gap: 18px">{pill(T,"Add account","Where is your mail?",rnd(T, ln(BACK),"Back"),rnd(T, ic("About"),"Help"))}<div style="display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 16px; margin-top: 6px">{g}</div>{how}</div></div>'
    return desk(T, titlebar(T, gnome) + f'<div style="flex: 1; min-height: 0; display: flex; gap: 16px; padding: 4px 16px 16px">{sidebar(T,"linux",False)}{main}</div>', 0)

def switch(T, on): return f'<span aria-hidden="true" style="width: 52px; height: 32px; box-sizing: border-box; border-radius: 99px; padding: 4px; background: {T["pri"] if on else T["tonal"]}; {"" if on else "box-shadow: inset 0 0 0 1.5px "+T["line"]+";"} display: flex; justify-content: {"flex-end" if on else "flex-start"}; flex: none"><span style="width: 24px; height: 24px; border-radius: 99px; background: {T["onpri"] if on else T["line"]}"></span></span>'
def opt(T, icon, t, s, right): return f'<div style="display: flex; align-items: center; gap: 14px; padding: 13px 18px"><div style="width: 46px; height: 46px; border-radius: 99px; background: {T["pri"]}24; display: grid; place-items: center; flex: none">{ic(icon,24,T["pri"])}</div><div style="flex: 1; min-width: 0"><div style="font-size: 16px; font-weight: 600">{t}</div><div style="font-size: 13px; color: {T["mut"]}; margin-top: 1px">{s}</div></div>{right}</div>'
def win_account(T):
    L = over(T,"Accounts","4px 4px 0") + "" ; ar = acct_rows(T,"pc",["Up to date","Up to date","Up to date","Setting up"])
    L += card(T, rule(T).join(ar[:3])) + card(T, ar[3], f'outline: 2px solid {T["pri"]}; outline-offset: -1px')
    L += btn(T,"Add another account","Add","line",52)
    left = f'<div style="width: 380px; flex: none; display: flex; flex-direction: column; gap: 14px">{pill(T,"Accounts","4 accounts",brand(T),rnd(T, ic("Sync"),"Check mail now"))}{L}</div>'
    a = f'<div style="font-size: 18px; font-weight: 600">Sign-in</div>' + field(T,"Email address","old@example.net","",typ="email") + field(T,"Password","samplesample","",typ="password")
    a += f'<div style="font-size: 18px; font-weight: 600; margin-top: 6px">Servers</div>' + fr(field(T,"Incoming (POP3)","pop.example.net"),field(T,"Port","995","width: 92px; flex: none")) + fr(field(T,"Outgoing (SMTP)","smtp.example.net"),field(T,"Port","465","width: 92px; flex: none"))
    a += f'<div style="display: flex; align-items: center; gap: 10px; font-size: 13px; font-weight: 500; color: {T["good"]}">{ic("Lock",20)}SSL/TLS on both servers</div>'
    val = lambda t: f'<span style="display: flex; align-items: center; gap: 6px; font-size: 14px; font-weight: 600; white-space: nowrap">{t}{ln(DOWN,18,2.2,T["mut"])}</span>'
    o = opt(T,"Cloud","Leave a copy on the server","So other devices can still download it",switch(T,1))+rule(T)+opt(T,"Trash","Remove from server","Clears old copies to free space",val("After 14 days"))+rule(T)+opt(T,"History","Check for new mail","While beMAIL is open",val("Every 10 min"))+rule(T)+opt(T,"Folder","Save mail to","Documents\\beMAIL\\Old mailbox",val("Change"))+rule(T)+opt(T,"Inbox","Show in All inboxes","Mix with your IMAP accounts",switch(T,1))
    note = f'<div style="display: flex; align-items: center; gap: 14px; padding: 16px 18px"><div style="width: 46px; height: 46px; border-radius: 99px; background: {T["acc"]}24; display: grid; place-items: center; flex: none">{ic("Device",24,T["acc"])}</div><div style="flex: 1"><div style="font-size: 15px; font-weight: 600">This mail lives on this PC</div><div style="font-size: 13px; line-height: 1.4; color: {T["mut"]}">POP3 has no folders or read status to sync. Back up to keep it safe.</div></div>{btn(T,"Back up","Backup","acc",44,"",None,14)}</div>'
    cols = f'<div style="display: flex; gap: 16px; align-items: stretch">{card(T,a,"flex: 1; min-width: 0; box-sizing: border-box; padding: 20px; display: flex; flex-direction: column; gap: 14px")}<div style="flex: 1.15; min-width: 0; display: flex; flex-direction: column; gap: 16px">{card(T,o,"padding: 4px 0")}{card(T,note)}</div></div>'
    foot = f'<div style="display: flex; justify-content: flex-end; gap: 10px">{btn(T,"Cancel",None,"tonal",52,"padding: 0 26px")}{btn(T,"Test and connect","Check","pri",52,"padding: 0 24px")}</div>'
    right = f'<div style="flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 16px"><div style="width: 420px; align-self: center">{seg(T,"POP3")}</div>{cols}{foot}</div>'
    return desk(T, titlebar(T)+f'<div style="flex: 1; min-height: 0; display: flex; gap: 16px; padding: 4px 16px 16px">{rail(T,"Accounts")}{left}{right}</div>', 0)

BOARDS = [ # file, title, body, x, y, w, h, interactive
 ("Main","Android · Inbox",inbox(DARK),0,0,390,844,1),("Message","Android · Message",message(DARK),470,0,390,844,1),("Compose","Android · Reply",compose(DARK),940,0,390,844,1),
 ("Accounts","Android · Accounts",accounts(DARK),1410,0,390,844,1),("AddAccount","Android · Add account",addacct(DARK),1880,0,390,844,1),("InboxLight","Android · Inbox, light",inbox(LIGHT),2350,0,390,844,0),
 ("MacInbox","Mac · Inbox",mac(DARK),0,1240,1440,900,0),("MacCompose","Mac · Reply window, light",mac_compose(LIGHT),1520,1240,1440,900,0),
 ("AndroidScrolled","Android · Scrolling down, bar hidden",inbox(DARK,300),2820,0,390,844,0),("AddProvider","Android · Choose account type",add_provider(DARK),3290,0,390,844,1),("SignIn","Android · Gmail sign-in",signin(DARK),3760,0,390,844,1),("SignInOutlook","Android · Outlook sign-in",signin(DARK,"Outlook","Microsoft"),4230,0,390,844,1),
 ("LinuxInbox","Linux · Inbox",linux(DARK),0,3840,1440,900,0),("LinuxAdd","Linux · Add account, light",linux_add(LIGHT),1520,3840,1440,900,0),
 ("WindowsInbox","Windows · Inbox, light",win(LIGHT),0,2540,1440,900,0),("WindowsAccount","Windows · POP3 account",win_account(DARK),1520,2540,1440,900,0)]
CSS = "body{margin:0;font-family:Outfit,sans-serif;font-feature-settings:'tnum'}a{color:inherit;text-decoration:none}a:hover{color:inherit}button,input{font-family:inherit}.sc{scrollbar-width:none}.sc::-webkit-scrollbar{display:none}.bar{transition:transform .36s cubic-bezier(.2,.8,.2,1),opacity .24s ease,visibility .36s}@media (prefers-reduced-motion: reduce){.bar{transition:none}}"
LOGIC = """
state = { hidden: false };
renderVals() {
const hidden = this.state.hidden;
return {
onScroll: (e) => {
const el = e.currentTarget, y = el.scrollTop, last = this.lastY || 0;
if (y < 24) { this.lastY = y; if (this.state.hidden) this.setState({ hidden: false }); return; }
if (y > el.scrollHeight - el.clientHeight - 2) return;
if (Math.abs(y - last) < 8) return;
this.lastY = y;
if ((y > last) !== this.state.hidden) this.setState({ hidden: y > last });
},
barMove: hidden ? 'translateY(-112px)' : 'translateY(0px)', barFade: hidden ? 0 : 1, barShow: hidden ? 'hidden' : 'visible'
};
}
"""
def dc(t, body, w, h):
    return f'''<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>{t}</title>
<script src="./support.js"></script>
</head>
<body>
<x-dc>
<helmet>
<link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=Outfit:wght@400;500;600;700;800&amp;display=swap">
<style>
{CSS}
</style>
</helmet>
{body}
</x-dc>
<script type="text/x-dc" data-dc-script data-props='{{"$preview":{{"width":{w},"height":{h}}}}}'>
class Component extends DCLogic {{
{LOGIC.strip() if "onScroll" in body else "renderVals() { return {}; }"}
}}
</script>
</body>
</html>
'''
if __name__ == "__main__":
    P_ = HERE/"canvas/project"; P_.mkdir(parents=True, exist_ok=True); (HERE/"png").mkdir(exist_ok=True)
    # The live index is the source of truth for positions; only boards it lacks are added.
    idx = json.loads((P_/"canvas.json").read_text())
    for f,t,b,x,y,w,h,i in BOARDS:
        (P_/f"{f}.dc.html").write_text(dc(t,b,w,h))
        k = f+".dc.html"
        if k not in idx["boards"]:
            idx["boards"][k] = dict(x=x,y=y,w=w,h=h,title=t,radius=36 if w==390 else 14, **({"is_interactive":True} if i else {}))
            idx["order"].append(k)
    idx["boards"]["AddAccount.dc.html"]["title"] = "Android · Other account, IMAP"
    idx["notes"].setdefault("linux", dict(x=0,y=3580,text="Linux",kind="title1",maxW=2740,w=240))
    (P_/"canvas.json").write_text(json.dumps(idx,indent=1,ensure_ascii=False))
    still = lambda b: b.replace("{{ barMove }}","none").replace("{{ barFade }}","1").replace("{{ barShow }}","visible").replace(' onScroll="{{ onScroll }}"',"")
    from playwright.sync_api import sync_playwright
    font=(HERE/"fonts/outfit_variable.ttf").resolve().as_uri()
    with sync_playwright() as p:
        br=p.chromium.launch(executable_path="/usr/bin/google-chrome"); 
        for f,t,b,x,y,w,h,i in BOARDS:
            tmp=HERE/"png/_t.html"; tmp.write_text(f'<!doctype html><meta charset=utf-8><style>@font-face{{font-family:Outfit;src:url("{font}");font-weight:100 900}}{CSS}</style>{still(b)}')
            pg=br.new_page(viewport=dict(width=w,height=h),device_scale_factor=2 if w==390 else 1.5); pg.goto(tmp.as_uri()); pg.wait_for_timeout(200)
            pg.screenshot(path=str(HERE/f"png/{f}.png")); pg.close()
        tmp.unlink()
        def sheet(names,out,scale):
            im="".join(f'<img src="{(HERE/f"png/{n}.png").as_uri()}" style="width:{s}px;border-radius:{r}px;box-shadow:0 16px 44px rgba(0,0,0,.35)">' for n,s,r in names)
            tmp.write_text(f'<body style="margin:0;padding:28px;background:#5f6470;display:inline-flex;gap:28px;flex-wrap:nowrap">{im}')
            pg=br.new_page(viewport=dict(width=800,height=600),device_scale_factor=scale); pg.goto(tmp.as_uri()); pg.wait_for_timeout(300); pg.locator("body").screenshot(path=str(HERE/f"png/{out}.png")); pg.close(); tmp.unlink()
        sheet([(n,390,30) for n in ("Main","Message","Compose")],"sheet-android-1",1.2)
        sheet([(n,390,30) for n in ("Accounts","AndroidScrolled","InboxLight")],"sheet-android-2",1.2)
        sheet([(n,390,30) for n in ("AddProvider","SignIn","AddAccount")],"sheet-android-3",1.2)
        br.close()
