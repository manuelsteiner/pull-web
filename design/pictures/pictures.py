#!/usr/bin/env python3
"""The drawings of brewers, machines, prep tools, grinders and kettles.

Our own drawings, made of a few shared shapes and tones, so they look like
one set in light and dark. Run it after a change:

    python3 design/pictures/pictures.py             # the server's files
    python3 design/pictures/pictures.py --app DIR   # SVGs for the app

The first writes crates/pull-domain/src/pictures.txt (key, tab, SVG body)
and the tones in static/pull.css. The second writes KEY-light.svg and
KEY-dark.svg with plain colours, for an asset catalogue. What a picture is
called and which names it matches is in crates/pull-domain/src/pictures.rs.
"""
import math, pathlib, re, sys

ROOT = pathlib.Path(__file__).resolve().parents[2]

# Tones: light, dark. crema and card are the design tokens.
TONES = {
    'body': ('#EFEBE2', '#5B564F'), 'shade': ('#DCD5C8', '#46423C'), 'inside': ('#F8F5EE', '#716B62'), 'metal': ('#C9C2B5', '#857F74'), 'edge': ('#A8A092', '#A8A195'),
    'black': ('#45413B', '#282623'), 'black2': ('#5A554D', '#36332F'), 'black3': ('#33302B', '#1C1B19'), 'black-edge': ('#25221E', '#857F74'), 'handle': ('#45413B', '#57524B'),
    'coffee': ('#BC9C80', '#7B5434'), 'crema': ('#9C7440', '#C9A97A'), 'card': ('#FFFDF8', '#141413'),
}
# Class: fill, stroke, stroke width. A later class on the same shape wins.
STYLE = {
    'g': ('body', 'edge', 1), 'g2': ('shade', 'edge', 1), 'in': ('inside', 'edge', 1), 'm': ('metal', 'edge', 1),
    'k': ('black', 'black-edge', 1), 'k2': ('black2', 'black-edge', 1), 'k3': ('black3', None, 0), 'k3x': ('black3', None, 0), 'ki': ('black3', 'black-edge', 1),
    'a': ('crema', None, 0), 'ac': (None, 'crema', 1.6), 'cf': ('coffee', None, 0), 'wt': ('shade', None, 0), 'ol': (None, 'edge', 1),
    'l': (None, 'edge', 1), 'l2': (None, 'card', 1.6), 'l3': (None, 'edge', 1.6), 'nd': (None, 'edge', 1.4), 'kl': (None, 'black-edge', 1), 'dt': ('edge', None, 0),
    'hd': (None, 'shade', 4.5), 'sh': ('#00000029', None, 0),
}
def style(cls):
    fill = stroke = None; width = 0
    for c in cls.split():
        if c in STYLE: fill, stroke, width = STYLE[c]
        elif c == 'ns': stroke = None
        elif c == 'nf': fill = None
        elif c == 'th': width = 2.6
        elif c == 'th2': stroke = 'handle'
        elif c == 'bt': stroke, width = 'handle', 5
        elif c == 'wn': stroke, width = 'metal', 3
        elif c == 'wn2': width = 2.6
    return fill, stroke, width

def p(c,d): return f'<path class="{c}" d="{d}"/>'
def el(c,x,y,rx,ry): return f'<ellipse class="{c}" cx="{x}" cy="{y}" rx="{rx}" ry="{ry}"/>'
def rr(c,x,y,w,h,r): return f'<rect class="{c}" x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}"/>'
A={}
# Vessel seen slightly from above: rim ellipse, tapered walls, a shaded left side.
def cup(x0,x1,y0,b0,b1,y1,ry=5,ryb=2.2,shade=.34,inner=True,c='g',s='g2'):
    cx=(x0+x1)/2; bx=(b0+b1)/2
    body=f'M{x0} {y0}A{(x1-x0)/2} {ry} 0 0 0 {x1} {y0}L{b1} {y1}A{(b1-b0)/2} {ryb} 0 0 1 {b0} {y1}Z'
    sx=x0+(x1-x0)*shade; tx=b0+(b1-b0)*shade
    dy=ry*math.sqrt(max(0,1-((sx-cx)/((x1-x0)/2))**2)); by=ryb*math.sqrt(max(0,1-((tx-bx)/((b1-b0)/2))**2))
    sh=f'M{x0} {y0}A{(x1-x0)/2} {ry} 0 0 0 {sx:.1f} {y0+dy:.1f}L{tx:.1f} {y1+by:.1f}A{(b1-b0)/2} {ryb} 0 0 1 {b0} {y1}Z'
    return p(c,body)+p(s+' ns',sh)+p('ol',body)+(el('in',cx,y0,(x1-x0)/2,ry) if inner else '')
# --- the shapes
n=10; f=[]
tx=lambda i: 48-35*math.cos(math.pi*i/n); bx=lambda i: 48-9*math.cos(math.pi*i/n)
ty=lambda i: (24 if i%2==0 else 28)+5*math.sin(math.pi*i/n)
for i in range(n):
    f.append(p('g' if i%2 else 'g2',f'M{tx(i):.1f} {ty(i):.1f}L{tx(i+1):.1f} {ty(i+1):.1f}L{bx(i+1):.1f} 74L{bx(i):.1f} 74Z'))
back='M'+'L'.join(f'{48-35*math.cos(math.pi*i/n):.1f} {(24 if i%2==0 else 20)-4*math.sin(math.pi*i/n):.1f}' for i in range(n+1))
front='L'.join(f'{tx(i):.1f} {ty(i):.1f}' for i in range(n,-1,-1))
A['origami']=p('in',back+'L'+front+'Z')+''.join(f)+p('a','M25 57.5h46a2.5 2.5 0 0 1 0 5H25a2.5 2.5 0 0 1 0-5Z')
A['orea-o1']=cup(18,78,32,33,63,72,6,2.6)+p('g ed','M13 57.5C18 55 25 59 32 59.5 42 60.5 54 60.5 64 59.5 71 59 78 55 83 57.5 85 59.5 81 62 76 62.5 60 65 36 65 20 62.5 15 62 11 59.5 13 57.5Z')
def teeth(x0,x1,y0,y1,k):
    w=(x1-x0)/k
    return ''.join(p('l',f'M{x0+w*(i+.5):.1f} {y0+2.6*math.sin(math.pi*(i+.5)/k):.1f}V{y1+2.6*math.sin(math.pi*(i+.5)/k):.1f}') for i in range(k))
dots=''.join(f'<circle class="dt" cx="{x}" cy="{y}" r="1"/>' for y,xs in ((19.4,(38,43,48,53,58)),(22,(33,38.5,45,51,57.5,63)),(24.6,(38,43,48,53,58))) for x in xs)
A['orea-z1']=cup(30,66,64,31,65,78,4,4,inner=False)+teeth(31,65,69.5,78,9)+cup(28,68,32,28,68,64,5,4.6,inner=False)+el('l',48,55,19.4,4.2)+p('g ed','M12 63C17 60.5 24 64 30 65 42 67 54 67 66 65 72 64 79 60.5 84 63 86 65 81 67.5 76 68 60 71 36 71 20 68 15 67.5 10 65 12 63Z')+cup(29,67,22,29,67,33,5.6,5,inner=False)+teeth(30,66,29,35,11)+el('in',48,22,19,5.6)+dots
A['stagg-x']=p('m','M35 72h26v6a13 2.6 0 0 1-26 0Z')+cup(21,75,66,21,75,69.5,5,4.6,inner=False,c='k2',s='k3')+cup(18,78,27,22,74,64,6,4.6,c='k',s='k3',inner=False)+el('ki',48,27,30,6)+p('in','M'+'L'.join(f'{48-27*math.cos(math.pi*i/12):.1f} {(22 if i%2 else 25)-3*math.sin(math.pi*i/12):.1f}' for i in range(13))+'L'+'L'.join(f'{48-27*math.cos(math.pi*i/12):.1f} {27+4.6*math.sin(math.pi*i/12):.1f}' for i in range(12,-1,-1))+'Z')
A['aeropress']=cup(39,57,15,39,57,46,2.4,2.4,inner=False)+cup(33,63,10,34,62,13.5,3,2.6,inner=False)+el('in',48,10,15,3)+cup(33,63,38,33,63,75,3.4,3.4,inner=False)+cup(35,61,50,35,61,56,2.8,2.8,inner=False,c='k',s='k3')+''.join(p('ac',f'M52 {y}h6') for y in (61,66,71))+el('in',48,38,15,3.4)+p('g','M39 38a9 2 0 0 0 18 0V30H39Z')+p('g2 ns','M39 38a9 2 0 0 0 5.6 1.85V30H39Z')+p('ol nf','M39 28V38a9 2 0 0 0 18 0V28')+p('k ed2','M20 76.5c0-2 12-3.6 28-3.6s28 1.6 28 3.6-12 3.6-28 3.6-28-1.600-28-3.600Z')+cup(35,61,80,36,60,84.500,2.4,2.2,inner=False,c='k',s='k3')
rib=lambda: ''.join(p('l',d) for d in ('M24 32C32 38 40 50 43 64','M36 35.500C42 42 46 54 47 65','M50 36C52 44 52 56 51 65','M64 34.500C61 44 57 56 54 64'))
hand='M75 32C90 30 92 48 78 54 73 56.500 68 57 66 56'
A['v60']=p('hd',hand)+cup(16,76,28,39,53,66,6,1.8)+rib()+cup(38,54,74,39,53,79,2,1.8,inner=False)+p('g ed','M20 71C20 68.500 32 67 46 67S72 68.500 72 71 60 75 46 75 20 73.500 20 71Z')
A['switch']=cup(18,78,20,40,56,56,6,1.800)+p('l','M26 24C34 30 42 42 45 55M39 27.500C45 34 48 45 48.500 56M54 27.500C56 35 55 47 52 55')+cup(32,64,52,28,68,72,4,4.4,c='k',s='k3',inner=False)+el('ki',48,52,16,4)+p('g','M40 50h16v2.500a8 1.800 0 0 1-16 0Z')+cup(37,59,76,38,58,82,2.4,2,c='k',s='k3',inner=False)+p('k ed2','M22 73.500C22 71 34 69.500 48 69.500S74 71 74 73.500 62 78 48 78 22 76 22 73.500Z')+p('ac th','M66 63L78 59.500')+'<circle class="a" cx="79" cy="59" r="3"/>'
A['wave']=p('hd','M74 35C90 32 91 51 78 55 73 56.500 69 56.500 67 55.500')+''.join(cup(16+i*3.6,76-i*3.6,31+i*7,18.6+i*3.6,73.4-i*3.6,37+i*7,5.6-i*.55,5-i*.55,inner=False) for i in range(4,-1,-1))+el('in',46,31,30,5.6)+cup(36,56,74,37,55,79,2.2,1.8,inner=False)+p('g ed','M20 71C20 68.500 32 67 46 67S72 68.500 72 71 60 75 46 75 20 73.500 20 71Z')
A['chemex']=p('g','M26 12A22 4.400 0 0 0 70 12L56 45 73 78C75 84 72 86 66 86H30C24 86 21 84 23 78L40 45Z')+p('g2 ns','M26 12A22 4.400 0 0 0 41 16.100L46 45 37 86H30C24 86 21 84 23 78L40 45Z')+p('cf','M28.500 67H67.500L73 78C75 84 72 86 66 86H30C24 86 21 84 23 78Z')+p('ol','M26 12A22 4.400 0 0 0 70 12L56 45 73 78C75 84 72 86 66 86H30C24 86 21 84 23 78L40 45Z')+el('in',48,12,22,4.400)+p('a','M35.200 34H60.800L56.500 44.500 61 54H35L39.500 44.500Z')+p('l2','M39 45.500H57')
A['clever']=p('hd','M75 34C89 32 90 50 78 54 74 55.500 70 55.500 68 54.500')+cup(17,77,30,30,64,70,6,3)+p('l','M31 36L38 71M47 37.500V73M63 36L56 71')+cup(30,64,70,28,66,78,3,3.200,inner=False,c='k',s='k3')
A['frenchpress']=p('hd th2','M69 30H78C82 30 83 33 83 37V68C83 72 81 73 77 73H69')+cup(27,69,28,27,69,82,4.400,4.400,inner=False)+p('cf','M27 58A21 4.400 0 0 0 69 58V82A21 4.400 0 0 1 27 82Z')+p('ol','M27 28A21 4.400 0 0 0 69 28V82A21 4.400 0 0 1 27 82Z')+p('ac th','M48 12V52')+el('a',48,54,19.500,3.600)+p('k ed2','M25 28C25 20 36 17.500 48 17.500S71 20 71 28C71 31 60 33 48 33S25 31 25 28Z')+'<circle class="a" cx="48" cy="11" r="3.600"/>'
def fac(x0,x1,y0,b0,b1,y1,c=('g2','g','g','g2')):
    k=len(c);t=[0,.2,.5,.8,1];o=''
    q=[0,2.200,3.200,2.200,0]
    for i in range(k):
        a,b=t[i],t[i+1]
        o+=p(c[i],f'M{x0+(x1-x0)*a:.1f} {y0+q[i]}L{x0+(x1-x0)*b:.1f} {y0+q[i+1]}L{b0+(b1-b0)*b:.1f} {y1+q[i+1]}L{b0+(b1-b0)*a:.1f} {y1+q[i]}Z')
    return o
A['moka']=p('k','M66 24H80C83 24 84 26 83 29L78 52H73L76.500 31H67Z')+fac(27,67,20,33,61,48)+p('g2','M27 20L22 23 29.500 32Z')+fac(33,61,53,27,67,82)+rr('m',31,48.500,32,6,2)+p('g','M27 20C32 15 40 13.500 47 13.500S62 15 67 20C60 24.500 34 24.500 27 20Z')+rr('k',43.500,7.500,7,6.500,2)
A['moka-venus']=p('m','M54.500 13.500L60.500 6.500 61.500 7.500 57.500 15.500Z')+p('k','M54.900 20C60 16 68 15.500 71.500 23L78 51.500C78.400 53.300 77.500 54 76 54H72.500C71 54 70.300 53.300 69.900 52L64.500 33C63 28.500 59 28.500 55.200 31.500Z')+p('g','M23.500 63C28 65.300 51.500 65.300 56 63L62 84.500C62.600 87 61 88.500 58 89.200 48 91 32 91 22.500 89.200 19.500 88.500 18 87 18.600 84.500Z')+p('g2 ns','M23.500 63C26 64.300 29 64.700 32 64.800L29.500 90C27 89.900 24.500 89.600 22.500 89.200 19.500 88.500 18 87 18.600 84.500Z')+p('ol nf','M23.500 63C28 65.300 51.500 65.300 56 63L62 84.500C62.600 87 61 88.500 58 89.200 48 91 32 91 22.500 89.200 19.500 88.500 18 87 18.600 84.500Z')+p('g','M22.500 8.500C24 10.500 24.600 12 24.600 15L23.500 60.500C28 63 51 63 55.500 60.500L55 14.500Z')+p('g2 ns','M22.500 8.500C24 10.500 24.600 12 24.600 15L23.500 60.500C25.500 61.700 29 62.200 32 62.300V10.200Z')+p('ol nf','M22.500 8.500C24 10.500 24.600 12 24.600 15L23.500 60.500C28 63 51 63 55.500 60.500L55 14.500Z')+p('kl','M23.600 61.800C28 64.300 51.500 64.300 55.800 61.800')+p('l','M23.500 9.400C33 10.500 46 13 54.800 15.800')+'<circle class="m" cx="27" cy="71" r="2.600"/>'
A['siphon']=p('hd th2','M78 86V28')+p('m','M44 86H84a2 2 0 0 1 0 4H44a2 2 0 0 1 0-4Z')+cup(24,60,12,25,59,34,3.800,8,inner=False)+el('in',42,12,18,3.800)+p('l','M42 42V62')+'<circle class="g" cx="42" cy="66" r="16"/>'+p('cf','M26.500 69H57.500A16 16 0 0 1 26.500 69Z')+'<circle class="ol nf" cx="42" cy="66" r="16"/>'+p('k','M35.500 41H48.500L47 51.500H37Z')+p('m','M47 44H80v4.500H47Z')
A['cezve']=p('a','M63 40L90 26C93 25 94.500 29 92 30.500L64 46Z')+p('g','M24 34A20 4.400 0 0 0 64 34C62 44 60 46 64 56 69 70 66 78 58 78H30C22 78 19 70 24 56 28 46 26 44 24 34Z')+p('g2 ns','M24 34A20 4.400 0 0 0 38 38.200C38 48 36 52 36 60 36 70 37 78 38 78H30C22 78 19 70 24 56 28 46 26 44 24 34Z')+p('ol','M24 34A20 4.400 0 0 0 64 34C62 44 60 46 64 56 69 70 66 78 58 78H30C22 78 19 70 24 56 28 46 26 44 24 34Z')+el('in',44,34,20,4.400)
A['coldbrew']=p('g','M38 16H58V28C58 34 68 36 68 46V80C68 84 65 86 61 86H35C31 86 28 84 28 80V46C28 36 38 34 38 28Z')+p('g2 ns','M38 16H45V28C45 36 38 38 38 48V86H35C31 86 28 84 28 80V46C28 36 38 34 38 28Z')+p('cf','M28 50H68V80C68 84 65 86 61 86H35C31 86 28 84 28 80Z')+p('ol','M38 16H58V28C58 34 68 36 68 46V80C68 84 65 86 61 86H35C31 86 28 84 28 80V46C28 36 38 34 38 28Z')+rr('k',36,9,24,9,3)
A['dripper']=cup(18,78,28,40,56,66,6,2)+cup(38,58,72,39,57,78,2.200,2,inner=False)+p('g ed','M22 70C22 67.500 34 66 48 66S74 67.500 74 70 62 74 48 74 22 72.500 22 70Z')
c=lambda k,x,y,r: f'<circle class="{k}" cx="{x}" cy="{y}" r="{r}"/>'
# O2 a little shorter
A['orea-o2']=cup(17,79,25,33,63,77,6,2.6)+p('g ed','M12 60C17 57.5 24 61.5 31 62 42 63 54 63 65 62 72 61.5 79 57.5 84 60 86 62 82 64.5 77 65 60 67.5 36 67.5 19 65 14 64.5 10 62 12 60Z')
disc='M20 71C20 68.500 32 67 46 67S72 68.500 72 71 60 75 46 75 20 73.500 20 71Z'
def perf(cx,cy,rx,ry,rows,step,r=1):
    o=''
    for j in range(-rows,rows+1):
        y=cy+j*ry/(rows+.8); w=rx*math.sqrt(max(0,1-((y-cy)/ry)**2))-3; x=-(int(w/step))*step+(step/2 if j%2 else 0)
        while x<=w+.01:
            if x>=-w-.01: o+=f'<circle class="dt" cx="{cx+x:.1f}" cy="{y:.1f}" r="{r}"/>'
            x+=step
    return o
# --- more brewers
A['april']=cup(20,76,34,32,64,66,6,2.6)+''.join(p('l',f'M{x0} {y0}L{x1} 67') for x0,y0,x1 in((31,38.5,38),(48,40,48),(65,38.5,58)))+p('g ed','M18 69C18 66 32 65 48 65S78 66 78 69 64 73.500 48 73.500 18 72 18 69Z')+cup(38,58,73,38,58,77,2,1.8,inner=False)
A['kono']=cup(16,76,24,39,53,64,6,1.8)+''.join(p('l',d) for d in('M37 47L42 65','M46 47V66','M55 47L50 65'))+cup(38,54,74,39,53,79,2,1.8,inner=False)+p('a',disc)
A['december']=cup(18,78,28,33,63,62,6,2.6)+cup(31,65,62,31,65,70,3,3,inner=False,c='k',s='k3')+cup(35,61,72,35,61,76,2.4,2.4,inner=False)+p('ac th','M65 66.500H78')+c('a',80,66.5,2.6)
A['tricolate']=cup(30,66,24,30,66,64,5,5)+cup(26,70,64,28,68,76,5,5,inner=False,c='k',s='k3')+cup(27,69,14,29,67,24,5,5,inner=False,c='k',s='k3')+el('ki',48,14,21,5)+perf(48,14,20,4.6,1,6)
A['woodneck']=p('hd','M70 32H78')+p('cf','M28 72C28 66 34 62 48 62S68 66 68 72C68 82 62 86 48 86S28 82 28 72Z')+p('ol','M38 52H58V56C58 60 68 63 68 73 68 82 62 86 48 86S28 82 28 73C28 63 38 60 38 56Z')+p('g','M24 30C28 34 38 35 48 35S68 34 72 30C70 46 62 62 48 66 34 62 26 46 24 30Z')+p('g2 ns','M24 30C27 33 32 34.300 37 34.700 38 48 41 58 48 66 34 62 26 46 24 30Z')+el('in',48,30,24,5)+p('ac th','M24 30H12')+p('a','M4 28h12a2 2 0 0 1 0 4H4a2 2 0 0 1 0-4Z')
A['karlsbad']=p('hd','M66 56C80 52 82 74 66 76')+cup(28,68,50,28,68,82,4.4,4.4,inner=False)+p('g','M28 58L20 54 28 68Z')+cup(31,65,26,31,65,50,4,4,inner=False)+cup(28,68,20,30,66,26,4.4,4,inner=False)+p('g','M28 20C32 12 40 10 48 10S64 12 68 20C68 23 58 25 48 25S28 23 28 20Z')+c('g',48,8.5,2.8)
A['moccamaster']=rr('m',20,82,56,5,2)+rr('g',62,14,12,68,2)+p('g2 ns','M62 16a2 2 0 0 1 2-2h2v68h-4Z')+rr('k',24,12,52,6,2)+p('m','M34 18h16v5H34Z')+cup(26,58,24,34,50,40,3,2,c='k',s='k3',inner=False)+p('hd th2','M56 54C64 54 64 70 55 72')+p('g','M34 48H50L56 60V76a4 4 0 0 1-4 4H32a4 4 0 0 1-4-4V60Z')+p('cf','M28 64H56V76a4 4 0 0 1-4 4H32a4 4 0 0 1-4-4Z')+p('ol','M34 48H50L56 60V76a4 4 0 0 1-4 4H32a4 4 0 0 1-4-4V60Z')+rr('k',32,43.5,20,5,2)+rr('a',65.5,70,5,7,1.5)
A['xbloom']=rr('g',30,10,36,76,8)+p('g2 ns','M38 10h4v76h-4a8 8 0 0 1-8-8V18a8 8 0 0 1 8-8Z')+rr('k',35,16,26,12,4)+c('a',48,22,3.2)+rr('k',35,38,26,38,4)+p('g','M40 42H56L52.500 54H43.500Z')+p('cf','M41 64H55V72H41Z')+p('l','M41 59H55V72H41Z')
# --- machines
def lm(x0,x1,screen):
    m=48;w=x1-x0
    o=p('hd','M%s 42C%s 48 %s 50 %s 56S%s 64 %s 67'%(x1-6,x1+2,x1-1,x1+1,x1+3,x1+2)).replace('class="hd"','class="hd wn"')
    o+=rr('k',x0+4,80,w-8,6,1.5)
    o+=p('g2',f'M{x0+6} 42H{x1-6}L{x1-8} 68H{x0+8}Z')
    for x in(x0+13,x1-13): o+=c('in',x,51,4.4)+p('ac',f'M{x} 51L{x+2} 48.500')
    o+=p('m','M41.500 42H54.500V47.500H41.500Z')+rr('k',40.5,46.5,15,4.5,2)+p('k','M45 50H51L51.800 63A3.800 3.800 0 0 1 44.200 63Z')
    o+=p('in',f'M{x0+4} 13H{x1-4}L{x1} 21H{x0}Z')+''.join(p('l',f'M{x0+w*a:.1f} 14.500L{x0+w*b:.1f} 19.500') for a,b in((.24,.21),(.38,.365),(.5,.5),(.62,.635),(.76,.79)))
    o+=p('g',f'M{x0} 21H{x1}V41a2 2 0 0 1-2 2H{x0+2}a2 2 0 0 1-2-2Z')+p('g2 ns',f'M{x0} 21H{x0+w*.16:.1f}V43H{x0+2}a2 2 0 0 1-2-2Z')
    o+=c('k',x0+8.5,33,4.6)+c('k',x1-8.5,33,4.6)+c('m',x0+8.5,33,1.6)+c('m',x1-8.5,33,1.6)
    o+=p('k','M37 31.500C40 28.500 46 29.500 50 29.500L52 27.500H58L59 37H53L51 35.500C46 36.500 40 37 37 35Z')
    if screen: o+=rr('k',44.5,22.5,7,4,1)
    o+=p('m',f'M{x0+5} 66H{x1-5}L{x1-1} 72H{x0+1}Z')+''.join(p('l',f'M{x0+w*a:.1f} 66.500L{x0+w*b:.1f} 71.500') for a,b in((.2,.17),(.35,.335),(.5,.5),(.65,.665),(.8,.83)))
    o+=p('g',f'M{x0-1} 72H{x1+1}V81a2 2 0 0 1-2 2H{x0+1}a2 2 0 0 1-2-2Z')+p('g2 ns',f'M{x0-1} 72H{x0+w*.16:.1f}V83H{x0+1}a2 2 0 0 1-2-2Z')+p('ac',f'M{x1-19} 78.500H{x1-5}')
    return o
M={}
M['linea-micra']=lm(22,74,False); M['linea-mini']=lm(13,83,True)
def pf(x,y,h=13): return p('m',f'M{x-7} {y}H{x+7}V{y+5}H{x-7}Z')+rr('k',x-8,y+4,16,4.5,2)+p('k',f'M{x-3} {y+8}H{x+3}L{x+3.6} {y+8+h-3}A3.600 3.600 0 0 1 {x-3.6} {y+8+h-3}Z')
def box(x,y,w,h,r=2,s=.16): return rr('g',x,y,w,h,r)+p('g2 ns',f'M{x+r} {y}H{x+w*s:.1f}V{y+h}H{x+r}a{r} {r} 0 0 1-{r}-{r}V{y+r}a{r} {r} 0 0 1 {r}-{r}Z')+rr('ol nf',x,y,w,h,r)
wand=lambda x,y,d=1: p('hd wn',f'M{x} {y}C{x+5*d} {y+6} {x+3*d} {y+10} {x+5*d} {y+22}')
feet=lambda a,b,y=83: rr('k',a,y,6,4,1)+rr('k',b,y,6,4,1)
M['e61']=p('l3','M20 16V9H76V16')+feet(20,70)+box(14,16,68,56)+wand(74,46)+wand(22,46,-1)+c('in',30,24.5,4.6)+c('in',66,24.5,4.6)+p('ac','M30 24.500L32 22M66 24.500L68 22')+c('k',22,42,4.6)+c('k',74,42,4.6)+c('m',22,42,1.6)+c('m',74,42,1.6)+rr('m',42,24,12,20,5)+rr('m',39,40,18,8,3)+p('ac th','M53 30L62 34')+c('a',63.5,34.6,2.8)+pf(48,46,14)+p('m','M16 70H80V74H16Z')+box(12,73,72,11)
M['gaggia-classic']=feet(28,62)+box(26,38,44,38,2)+wand(68,38)+box(23,13,50,27,3)+''.join(rr('k',x,19,9,5.5,1.4) for x in(31,43.5,56))+p('ac','M34 21.800H37')+p('m','M30 30H66V32H30Z')+pf(48,40,12)+p('m','M26 68H70V72H26Z')+box(22,71,52,13)
M['barista-express']=p('k','M20 14H40L37 24H23Z')+rr('k3x',18,10,24,4.5,2)+feet(16,74)+box(12,24,72,50,4)+wand(76,48)+c('in',48,34,6.2)+p('ac','M48 34L51 30.500')+c('m',24,34,3.6)+c('m',66,34,2.4)+c('m',74,34,2.4)+p('g2','M18 44H78V70H18Z')+p('k','M23 44H35V50H31V54H27V50H23Z')+pf(56,44,11)+p('m','M14 69H82V73H14Z')+box(10,72,76,12,3)
M['bambino']=feet(32,58)+box(32,36,32,38,2)+wand(64,38)+box(27,20,42,20,6)+''.join(c('m',x,27.5,2) for x in(35,41.5,54.5,61))+c('a',48,27.5,2)+pf(48,40,12)+p('m','M30 69H66V73H30Z')+box(27,72,42,12,4)
M['decent']=feet(24,66)+box(26,42,44,32,2)+wand(70,46)+box(20,30,56,15,3)+p('k','M24 6H72L76 31H20Z')+p('k3x','M27 9H69L72.500 28H23.500Z')+p('ac','M29 25C36 25 36 13.500 43 13.500S56 16.500 67 21')+pf(48,45,11)+p('m','M22 69H74V73H22Z')+box(18,72,60,12,3)
M['robot']=el('g',48,82,24,5)+p('hd bt','M38 40L30 80M58 40L66 80')+p('hd bt','M38 26C26 20 20 30 14 46M58 26C70 20 76 30 82 46')+rr('k',9,44,8,14,4)+rr('k',79,44,8,14,4)+box(37,16,22,28,6,.3)+p('ac th','M48 16V8')+c('a',48,8,3)+pf(48,43,11)
M['flair']=p('k','M22 84C22 80 34 78.500 48 78.500S74 80 74 84 62 88 48 88 22 87 22 84Z')+p('hd bt','M60 80V34')+p('hd bt','M60 34L22 13')+p('a','M10 6.500L25 12.500 23 17 8 11A2.400 2.400 0 0 1 10 6.500Z')+c('m',60,34,3.4)+p('m','M43 24.500H47V38H43Z')+cup(37,53,36,37,53,56,2.4,2.4)+rr('m',35,48,28,4.5,1.6)+rr('k',35.5,56,19,6,2)+cup(38,52,69,40,50,79,2,1.6)
M['automatic']=feet(26,64)+box(22,22,52,62,6)+p('k','M30 12H66L69 22H27Z')+rr('k',30,28,36,13,3)+p('ac','M35 34.500H45')+c('m',58,34.5,2.4)+p('k','M34 46H62V74H34Z')+rr('m',41,46,14,10,2)+cup(41,55,63,43,53,73,2.2,1.8)+p('m','M26 74H70V78H26Z')
M['hand-press']=cup(38,58,14,38,58,34,3,3,c='k',s='k3',inner=False)+el('ki',48,14,10,3)+cup(35,61,34,35,61,58,3.6,3.6,c='k',s='k3',inner=False)+p('ac th','M35 46A13 3.600 0 0 0 61 46')+cup(37,59,58,42,54,66,3,2,c='m',s='m',inner=False)+cup(36,60,74,39,57,86,3,2.4)
M['machine']=feet(22,68)+box(24,38,48,38,2)+wand(72,40)+box(18,16,60,24,4)+c('in',30,28,4.6)+p('ac','M30 28L32 25.500')+c('k',66,28,4.4)+c('m',66,28,1.6)+rr('m',42,25,12,6,3)+pf(48,40,12)+p('m','M20 69H76V73H20Z')+box(16,72,64,12,3)
# --- prep tools
T={}
needles=lambda xs,y0,y1,s: ''.join(p('nd',f'M{x} {y0}L{48+(x-48)*s:.1f} {y1}') for x in xs)
T['tamper']=cup(22,74,68,22,74,78,6,6,c='m',s='g2',inner=False)+el('in',48,68,26,6)+cup(43,53,54,41,55,67,2,3,c='m',s='g2',inner=False)+p('a','M36 26C36 18 41 15 48 15S60 18 60 26C60 36 55 40 55 50 55 56 41 56 41 50 41 40 36 36 36 26Z')+p('sh ns','M36 26C36 18 41 15 46 15 42 22 44 34 45 53.500 42.500 53 41 52 41 50 41 40 36 36 36 26Z')
T['tamper-spring']=cup(24,72,74,24,72,81,5,5,c='m',s='g2',inner=False)+cup(19,77,68,19,77,73,6,6,c='k',s='k3',inner=False)+el('k',48,68,29,6)+cup(42,54,52,42,54,67,2.4,3,c='m',s='g2',inner=False)+p('k','M33 32L38 15C40 12.500 56 12.500 58 15L63 32 56 53C54 55.500 42 55.500 40 53Z')+p('k3','M33 32L38 15C39 13.600 42 13 44 12.800L43 32 46 55C43 54.800 40.500 54 40 53Z')+p('k nf','M33 32L38 15C40 12.500 56 12.500 58 15L63 32 56 53C54 55.500 42 55.500 40 53Z')
T['tamper-electric']=cup(31,65,80,32,65,88.500,3.500,3.500,c='m',s='g2',inner=False)+p('k','M21 61L15 68.500V79.500C15 86 29 91 48 91S81 86 81 79.500V68.500L75 61Z')+p('k3 ns','M21 61L15 68.500V79.500C15 83.500 20 86.700 28 88.700V62Z')+p('k3x','M56 90.700V86.500C62 86 67 85 71 83.800V88C67 89.300 62 90.300 56 90.700Z')+p('ol nf','M21 61L15 68.500V79.500C15 86 29 91 48 91S81 86 81 79.500V68.500L75 61Z')+p('kl','M15 68.500C15 75 29 79.500 48 79.500S81 75 81 68.500')+cup(20,76,20,21,75,61,11,9.500,c='k',s='k3',inner=False)+''.join(p('kl',f'M{x} {y}V{y+z}') for x,y,z in((25.500,33,29),(31.500,36,29),(38.500,38,29),(45.500,38.500,29),(66,36.500,29),(71.500,33,28)))+rr('k2',51,41.500,10,22,5)+cup(17.500,78.500,16.500,17.500,78.500,20,11.500,11.500,c='k',s='k3',inner=False)+el('k2',48,16.500,30.500,11.500)+el('kl nf',48,16.500,26.500,9.500)+p('in','M34 10.800H60L63 18.500H31.500Z')+p('ac','M38 15H45M48 15H57')+el('k',48,22.300,4.600,2)
T['wdt']=p('hd bt th2','M30 40L22 82')+p('k','M14 84C14 80 28 78.500 46 78.500S78 80 78 84 64 88.500 46 88.500 14 87.500 14 84Z')+needles((38,41.5,45,48,51,54.5,58),38,80,1.5)+cup(35,61,12,38,58,40,3.4,3,c='k',s='k3',inner=False)+el('ki',48,12,13,3.4)+rr('k2',28,26,8,12,3)
T['wdt-flick']='<g transform="rotate(38 48 48)">'+needles((43,45.5,48,50.5,53),66,94,2.6)+p('m','M42 6H54V14H42Z')+p('g','M40 14H56V60L51 68H45L40 60Z')+p('g2 ns','M40 14H45V68L40 60Z')+p('ol','M40 14H56V60L51 68H45L40 60Z')+rr('ac nf',45.5,24,5.5,26,2.5)+'</g>'
T['distributor']=cup(22,74,60,22,74,74,7,7,c='m',s='g2',inner=False)+cup(18,78,38,18,78,58,8,8,c='k',s='k3',inner=False)+''.join(p('kl',f'M{48-30*math.cos(math.pi*k/20):.1f} {41+8*math.sin(math.pi*k/20):.1f}v15') for k in range(1,20))+el('k2',48,38,30,8)+el('ac nf',48,38,20,5)
T['puck-screen']=cup(12,84,46,12,84,48.500,17,17,c='m',s='g2',inner=False)+el('in',48,46,36,17)+perf(48,46,35,16,3,6.4,1.2)
T['metal-filter']=cup(16,80,48,16,80,49.6,15,15,c='m',s='m',inner=False)+el('in',48,48,32,15)+el('l',48,48,27,12.4)+perf(48,48,27,12,4,3.7,.75)
T['dosing-ring']=p('k','M12 44C14.500 50 15.500 54 14.500 59.500A33.500 14 0 0 0 81.500 59.500C80.500 54 81.500 50 84 44A38 15.500 0 0 1 12 44Z')+p('k3 ns','M12 44C14.500 50 15.500 54 14.500 59.500C15 64.500 21 69 30 71.300L30 53.700C20 51 14 48 12 44Z')+p('ol nf','M12 44C14.500 50 15.500 54 14.500 59.500A33.500 14 0 0 0 81.500 59.500C80.500 54 81.500 50 84 44')+p('k','M10 38A38 15.500 0 0 0 86 38V41.500A38 15.500 0 0 1 10 41.500Z')+''.join(p('kl',f'M{48-38*math.cos(math.pi*k/30):.1f} {38+15.5*math.sin(math.pi*k/30):.1f}v3.500') for k in range(2,29))+p('k3x','M22.800 47.800A35 13.500 0 1 1 73.200 47.800A27 10 0 0 0 22.800 47.800Z')+p('k2','M10 38A38 15.500 0 0 1 86 38A38 15.500 0 0 1 10 38ZM13 38A35 13.500 0 0 0 83 38A35 13.500 0 0 0 13 38Z')+p('kl','M22.800 47.800A27 10 0 0 1 73.200 47.800')
T['dosing-cup']=cup(24,72,24,28,68,76,6,5,shade=.3)+p('ac','M29 34A21 5 0 0 0 67.500 34')
T['portafilter']=cup(34,82,36,36,80,54,6,5,c='m',s='g2')+p('k','M46 60H70V65C70 70 64 71 58 71S46 70 46 65Z')+p('m','M35 41L26 43V49L35.500 50Z')+p('a','M28 42.500V50L8 57.500A5 5 0 0 1 5 48.500Z')
T['basket']=cup(18,78,30,24,72,60,8,7)+el('l',48,58,20,5)+perf(48,58.5,20,5,1,5)
T['paper-cone']=p('g','M14 24C26 19 62 19 80 24L52 80C50 83 46 83 44 80Z')+p('g2 ns','M14 24C22 21 30 20.400 36 20.400L47 82C46 82 45 81.500 44 80Z')+p('ol','M14 24C26 19 62 19 80 24L52 80C50 83 46 83 44 80Z')+p('in','M14 24C26 19 62 19 80 24 62 29 30 29 14 24Z')+p('l','M74 25L49.500 74M76.500 30L73 28M70.500 42L67 40M64.500 54L61 52M58.500 66L55 64')
def wave(n,x0,x1,b0,b1,y0,y1,amp):
    cx=(x0+x1)/2; R=(x1-x0)/2; bx=(b0+b1)/2; r=(b1-b0)/2; o=''
    X=lambda i: cx-R*math.cos(math.pi*i/n); B=lambda i: bx-r*math.cos(math.pi*i/n)
    Y=lambda i: y0+(amp if i%2 else 0)+6*math.sin(math.pi*i/n); Z=lambda i: y1+3*math.sin(math.pi*i/n)
    bk='L'.join(f'{X(i):.1f} {y0+(0 if i%2 else amp)-6*math.sin(math.pi*i/n):.1f}' for i in range(n+1)); fr='L'.join(f'{X(i):.1f} {Y(i):.1f}' for i in range(n,-1,-1))
    o=p('in','M'+bk+'L'+fr+'Z')
    for i in range(n): o+=p('g' if i%2 else 'g2',f'M{X(i):.1f} {Y(i):.1f}L{X(i+1):.1f} {Y(i+1):.1f}L{B(i+1):.1f} {Z(i+1):.1f}L{B(i):.1f} {Z(i):.1f}Z')
    return o
T['paper-wave']=wave(16,14,82,30,66,32,68,3)
T['paper-flat']=wave(6,14,82,30,66,30,68,0)
T['paper-round']=''.join(cup(16,80,y,16,80,y+4,14,14,inner=False) for y in(58,52,46))+el('in',48,46,32,14)+el('l',48,46,26,11)
T['spray']=cup(32,64,42,32,64,82,4,4,inner=False)+p('wt','M32 56A16 4 0 0 0 64 56V82A16 4 0 0 1 32 82Z')+p('ol','M32 42A16 4 0 0 0 64 42V82A16 4 0 0 1 32 82Z')+p('g','M41 30H55V36C58 38 64 38 64 42 64 45 56 46 48 46S32 45 32 42C32 38 38 38 41 36Z')+rr('k',39,20,18,11,3)+p('k','M42 12H54V20H42Z')+rr('m',36.5,13.5,6,4,1.4)+''.join(c('a',x,y,1.5) for x,y in((29,15.5),(23,11),(23,20),(16,15.5),(16,7),(16,24)))
T['shaker']=cup(26,70,20,32,64,54,5,4,c='m',s='g2',inner=False)+cup(30,66,56,24,72,74,4,6,c='m',s='g2',inner=False)+p('k','M24 20C24 16 34 14 48 14S72 16 72 20 62 25 48 25 24 24 24 20Z')+p('a','M44 6H52V15H44Z')+c('a',48,6,4.6)
T['scale']=p('k2','M20 40H76L88 66H8Z')+p('k','M8 66H88V72a3 3 0 0 1-3 3H11a3 3 0 0 1-3-3Z')+p('k3x','M26 43.500H70L76 57H20Z')+p('ac','M40 70.500H56')+c('m',18,70.5,1.6)+c('m',78,70.5,1.6)
T['server']=p('hd','M68 38C84 36 86 62 70 66')+p('g','M34 18H62L60 30C70 36 74 48 74 62 74 78 68 82 48 82S22 78 22 62C22 48 26 36 36 30Z')+p('cf','M22.500 56H73.500C74 58 74 60 74 62 74 78 68 82 48 82S22 78 22 62C22 60 22 58 22.500 56Z')+p('g2 ns','M34 18H41L42 31C34 36 31 46 31 54.500H22.700C23.500 44 28 35 36 30Z')+p('ol','M34 18H62L60 30C70 36 74 48 74 62 74 78 68 82 48 82S22 78 22 62C22 48 26 36 36 30Z')+el('in',48,18,14,3)
T['kettle']=p('g','M30 62C16 60 22 34 10 26L14 22C30 32 22 50 34 52Z')+p('k','M66 34H88V41H84V66C84 70 76 70 76 66V42H66Z')+p('g','M34 34H64L72 80C72 84 66 85 49 85S26 84 26 80Z')+p('g2 ns','M34 34H43L38 84.700C30 84 26 82.500 26 80Z')+p('ol','M34 34H64L72 80C72 84 66 85 49 85S26 84 26 80Z')+p('k','M34 34C34 29 40 27.500 49 27.500S64 29 64 34C64 36 58 37 49 37S34 36 34 34Z')+c('a',49,23.5,4)
T['spoon']='<g transform="rotate(35 48 48)">'+rr('m',45.5,30,5,58,2.5)+p('g','M34 18C34 8 41 2 48 2S62 8 62 18 55 34 48 34 34 28 34 18Z')+p('g2 ns','M34 18C34 8 41 2 48 2 43 8 41 26 48 34 41 34 34 28 34 18Z')+p('ol','M34 18C34 8 41 2 48 2S62 8 62 18 55 34 48 34 34 28 34 18Z')+'</g>'
T['melodrip']=p('g','M54 44L86 28C89 27 91 31 88.500 33L58 50Z')+cup(14,62,46,16,60,54,9,8.4,inner=False)+el('in',38,46,24,9)+perf(38,46,22,8.4,2,5.6,1)+p('ac','M28 66V72M38 69V77M48 66V72')
T['brush']='<g transform="rotate(35 48 48)">'+p('a','M44 4H52C55 4 56 30 55 50H41C40 30 41 4 44 4Z')+rr('m',38,50,20,8,1.6)+p('k','M39 58H57L60 86C54 89 42 89 36 86Z')+p('kl','M44 60L42.500 86M48 60V87M52 60L53.500 86')+'</g>'
T['tools']=p('nd','M36 40L28 12M41 40L36 8M46 40L44 7')+p('a','M56 44L62 14C63 9 70 10 69.500 15L64 44Z')+cup(24,72,40,28,68,82,6,5)

# --- grinders
G={}
G['allground']=p('g','M31.500 6H64.500L64.300 13C63.500 21 55.500 23 53.800 29H42.200C40.500 23 32.500 21 31.700 13Z')+p('g2 ns','M31.500 6H37.500L37.800 13C38.500 20 43 23 44.500 29H42.200C40.500 23 32.500 21 31.700 13Z')+p('cf','M31.900 14H64.100C62.800 21 55.500 23 53.800 29H42.200C40.500 23 33.200 21 31.900 14Z')+p('ol nf','M31.500 6H64.500L64.300 13C63.500 21 55.500 23 53.800 29H42.200C40.500 23 32.500 21 31.700 13Z')+rr('k',30.500,2.500,35,4.500,2)+p('hd th2 wn2','M35 29.500H47')+rr('m',62,74,5.500,8,1.500)+rr('k',37,30.500,22,6,1.500)+p('k','M36.500 36.500H59.500C60.500 54 63 70 63.500 86H32.500C33 70 35.500 54 36.500 36.500Z')+p('k3 ns','M36.500 36.500H41C40 54 38 70 38 86H32.500C33 70 35.500 54 36.500 36.500Z')+p('ol nf','M36.500 36.500H59.500C60.500 54 63 70 63.500 86H32.500C33 70 35.500 54 36.500 36.500Z')+rr('k2',40.500,38,15,19,6)+c('ac nf',48,47.500,4.200)+c('a',48,47.500,1.300)+p('k2','M43.500 60.500C45 58 51 58 52.500 60.500L51 64H45Z')+p('k3x','M42 66H54L55 81H41Z')+rr('m',39.500,74.500,17,2.600,1.300)+p('k','M32.500 84.500H63.500L65 90a1.500 1.500 0 0 1-1.500 2H32.500A1.500 1.500 0 0 1 31 90Z')+p('k3x','M34 92H38V94H34ZM58 92H62V94H58Z')
G['sculptor']=p('g','M12 76H86L88 87a2 2 0 0 1-2 2H16C12 89 9 82 12 76Z')+p('g2 ns','M12 76H24V89H16C12 89 9 82 12 76Z')+p('ol','M12 76H86L88 87a2 2 0 0 1-2 2H16C12 89 9 82 12 76Z')+box(52,40,21,37,1.500,.2)+c('m',65,69,4)+rr('g2',18,10,34,14,4)+rr('g',18,8,34,4,2)+rr('m',22,43,17,5,1.500)+p('k','M24 48H37L34.500 52H26.500Z')+rr('g',12,18,76,26,6)+p('g2 ns','M18 18h3v26h-3a6 6 0 0 1-6-6V24a6 6 0 0 1 6-6Z')+p('l','M21 29H82M82 18.500V43.500')+p('ac','M23 32.500H31')+cup(22,39,54,22,39,75,2,1.500,shade=.3)
G['aergrind']=p('m','M46 6H50V16H46Z')+cup(33,63,18,33,63,86,4.400,4.400,inner=False,c='k',s='k3')+el('k2',48,18,15,4.400)+p('a','M33 42A15 4.400 0 0 0 63 42V54A15 4.400 0 0 1 33 54Z')+p('sh ns','M33 42A15 4.400 0 0 0 42 46V58A15 4.400 0 0 1 33 54Z')+p('kl','M33 66A15 4.400 0 0 0 63 66')+p('m','M46 11H78V14.500H46Z')+p('k','M74 3H82V13H74Z')
G['comandante']=p('m','M44.500 12H51.500V18H44.500Z')+p('m','M46 11H80V14.500H46Z')+p('a','M76 1C82 0 84 4 83 8L81 13H76L74.500 8C73 4 73 1.500 76 1Z')+cup(33,63,19,33,63,60,4.400,4.400,inner=False,c='m',s='g2')+el('in',48,19,15,4.400)+p('a','M33 28A15 4.400 0 0 0 63 28V54A15 4.400 0 0 1 33 54Z')+p('sh ns','M33 28A15 4.400 0 0 0 42 32V58A15 4.400 0 0 1 33 54Z')+p('g','M35 62H61C62 66 65 67 65 71V84C65 87 58 89 48 89S31 87 31 84V71C31 67 34 66 35 62Z')+p('cf','M31 75H65V84C65 87 58 89 48 89S31 87 31 84Z')+p('ol','M35 62H61C62 66 65 67 65 71V84C65 87 58 89 48 89S31 87 31 84V71C31 67 34 66 35 62Z')
G['hand-grinder']=p('m','M45 10H51V18H45Z')+p('m','M46 11H80V14.500H46Z')+p('k','M75 2H83L82 13H76Z')+cup(33,63,20,33,63,64,4.400,4.400,inner=False)+el('in',48,20,15,4.400)+p('k','M33 34A15 4.400 0 0 0 63 34V52A15 4.400 0 0 1 33 52Z')+p('k3','M33 34A15 4.400 0 0 0 42 38V56A15 4.400 0 0 1 33 52Z')+cup(34.500,61.500,65,34.500,61.500,87,3.800,3.800,inner=False,c='m',s='g2')+p('ac','M34.500 70A13.500 3.800 0 0 0 61.500 70')
G['niche']=p('hd th2','M30 72C22 72 22 84 30 84')+box(28,54,40,32,3)+p('k','M36 60H60V84H36Z')+cup(40,56,66,40,56,82,2,1.800)+p('g','M22 40C22 22 34 16 48 16S74 22 74 40V50a4 4 0 0 1-4 4H26a4 4 0 0 1-4-4Z')+p('g2 ns','M22 40C22 22 34 16 40 16.400 34 22 31 30 31 54H26a4 4 0 0 1-4-4Z')+p('ol','M22 40C22 22 34 16 48 16S74 22 74 40V50a4 4 0 0 1-4 4H26a4 4 0 0 1-4-4Z')+el('m',48,17,11,3)+c('a',48,12.500,3.400)+c('m',48,38,7)+p('ac','M48 38L52 34')+p('a','M24 86H72V89.500a1.500 1.500 0 0 1-1.500 1.500H25.500A1.500 1.500 0 0 1 24 89.500Z')
G['ode']=p('k','M12 80H84V87a2 2 0 0 1-2 2H14a2 2 0 0 1-2-2Z')+rr('k',46,22,36,60,4)+p('k3','M50 22h3v60h-3a4 4 0 0 1-4-4V26a4 4 0 0 1 4-4Z')+rr('k2',14,22,68,26,4)+rr('k3x',24,10,44,12,3)+rr('kl nf',24,10,44,12,3)+c('m',26,35,8)+p('ac','M26 35L30.500 30.500')+cup(18,38,56,18,38,79,2.200,2)+p('ac','M66 74H74')
G['df64']=p('k','M36 4H54V20H36Z')+p('kl','M36 8H54M36 12H54M36 16H54')+p('g','M24 22L62 18 74 34 70 84H40L38 52 26 46Z')+p('g2 ns','M24 22L34 21 37 50 26 46Z')+p('ol','M24 22L62 18 74 34 70 84H40L38 52 26 46Z')+c('k',50,34,8)+p('ac','M50 34L54 29')+p('k','M27 46L37 50 35 58H28Z')+cup(22,38,64,23,37,82,2,1.600,c='m',s='g2')+p('k','M18 84H76V88a2 2 0 0 1-2 2H20a2 2 0 0 1-2-2Z')
G['eureka']=p('g','M34 6H62L58 24H38Z')+p('g2 ns','M34 6H42L44 24H38Z')+p('cf','M35.800 14H60.200L58 24H38Z')+p('ol','M34 6H62L58 24H38Z')+rr('k',32,3.500,32,4,2)+rr('g',26,24,44,62,7)+p('g2 ns','M33 24h1v62h-1a7 7 0 0 1-7-7V31a7 7 0 0 1 7-7Z')+rr('ol nf',26,24,44,62,7)+rr('k',38,31,20,10,2)+p('ac','M42 36H54')+p('k','M43 46H53V54L51 57H45Z')+p('hd th2 wn2','M38 63H58')+p('m','M34 76H62V80H34Z')+rr('k',28,86,40,3.500,1.500)
G['encore']=p('g','M30 8H66L60 34H36Z')+p('g2 ns','M30 8H40L43 34H36Z')+p('cf','M33 21H63L60 34H36Z')+p('ol','M30 8H66L60 34H36Z')+rr('k',28,4.500,40,4.500,2)+rr('m',33,33,30,6,2)+p('k','M30 39H66C70 39 71 42 71 46L74 84a3 3 0 0 1-3 3H25a3 3 0 0 1-3-3L25 46C25 42 26 39 30 39Z')+p('k3','M30 39H35L31 87H25a3 3 0 0 1-3-3L25 46C25 42 26 39 30 39Z')+p('g','M36 56H60V82H36Z')+p('cf','M36 70H60V82H36Z')+p('ol','M36 56H60V82H36Z')+c('m',67,64,3)
G['ek43']=p('g','M30 3H66L56 24H40Z')+p('g2 ns','M30 3H40L45 24H40Z')+p('ol','M30 3H66L56 24H40Z')+rr('g',14,24,68,24,5)+p('g2 ns','M19 24h6v24h-6a5 5 0 0 1-5-5V29a5 5 0 0 1 5-5Z')+rr('ol nf',14,24,68,24,5)+c('k',30,36,8)+c('m',30,36,2.600)+p('ac','M52 33H72')+box(46,48,28,34,1.500)+p('m','M24 48H36L34 58H26Z')+p('hd th2 wn2','M22 60H46')+p('g','M24 62H36V78H24Z')+p('k','M14 82H82V88a2 2 0 0 1-2 2H16a2 2 0 0 1-2-2Z')
G['grinder']=p('g','M28 5H68L56 27H40Z')+p('g2 ns','M28 5H38L45 27H40Z')+p('cf','M33.400 15H62.600L56 27H40Z')+p('ol','M28 5H68L56 27H40Z')+rr('m',38,27,20,5,1.500)+rr('g',28,32,40,54,4)+p('g2 ns','M32 32h3v54h-3a4 4 0 0 1-4-4V36a4 4 0 0 1 4-4Z')+rr('ol nf',28,32,40,54,4)+c('ac nf',48,42,4)+p('k','M42 51H54L51.500 60H44.500Z')+cup(41,55,65,42,54,82,1.800,1.500)+p('k','M23 86H73V90H23Z')
# --- kettles
K={}
K['stagg-ekg']=p('k2','M20 78H82L86 84H16Z')+p('k','M16 84H86V90a2 2 0 0 1-2 2H18a2 2 0 0 1-2-2Z')+p('ac','M26 88H36')+c('m',74,81,3)+p('k','M34 74C18 74 24 44 8 28L13 26C32 40 24 62 36 64Z')+p('k','M66 34H76V40H66Z')+p('a','M75 33L84 28 89 31 86.500 38 94 58C94.500 60 89 62 88 60L79.500 41.500H75Z')+p('k','M34 26H67C67 48 77 58 77 74C77 77 70 79 51 79S25 77 25 74C25 58 34 48 34 26Z')+p('k3','M34 26H42C42 50 35 60 35 78 28 77 25 76 25 74 25 58 34 48 34 26Z')+el('k2',50.500,26,16.500,3)+rr('a',44,18.500,13,4,2)+p('k','M48 22H53V25H48Z')
K['gooseneck-electric']=p('k','M18 84H82V89a2 2 0 0 1-2 2H20a2 2 0 0 1-2-2Z')+p('ac','M60 87.500H72')+p('g','M32 72C16 72 24 40 10 27L15 24.500C32 38 24 60 34 62Z')+p('hd th2 bt','M66 34H82C86 34 86 38 85 42L82 64')+cup(33,67,30,25,75,80,4.400,4.400,inner=False)+el('m',50,30,17,4.400)+c('k',50,24,3.400)
K['buono']=p('g','M32 72C14 74 22 40 10 28L15 25C32 38 24 60 34 62Z')+p('hd th2 bt','M66 40C88 36 88 66 72 70')+''.join(cup(34-i*2.200,66+i*2.200,34+i*11,31-i*2.200,69+i*2.200,45+i*11,4.200,4.200,inner=False) for i in range(3,-1,-1))+p('m','M34 34C34 28 41 26 50 26S66 28 66 34C66 36.500 59 38 50 38S34 36.500 34 34Z')+c('k',50,22,3.600)
K['kettle-electric']=p('k','M26 85H74V89a2 2 0 0 1-2 2H28a2 2 0 0 1-2-2Z')+p('hd th2 bt','M66 24H78C82 24 82 28 82 32V66C82 70 78 71 74 70')+p('g','M32 26L20 22 31 38Z')+cup(32,68,24,26,74,82,4.600,4.600,inner=False)+p('k','M32 24C32 18 40 16 50 16S68 18 68 24C68 27 60 28.600 50 28.600S32 27 32 24Z')+rr('wt',57,44,6,26,3)+rr('ol nf',57,44,6,26,3)+p('ac','M58 52H62M58 60H62')
K['kettle-stove']=p('g','M26 66L8 46 14 42 32 54Z')+p('hd th2 bt','M28 46C28 14 72 14 72 46')+p('g','M50 36C70 36 80 50 80 66 80 82 74 85 50 85S20 82 20 66C20 50 30 36 50 36Z')+p('g2 ns','M50 36C40 40 34 50 34 66 34 80 38 84 42 84.900 24 84 20 80 20 66 20 50 30 36 50 36Z')+p('ol','M50 36C70 36 80 50 80 66 80 82 74 85 50 85S20 82 20 66C20 50 30 36 50 36Z')+el('m',50,38,13,3.400)+c('a',50,32.500,3.600)

# --- true proportions
# Wider or narrower around the middle. Circles and corners stay round.
def wide(s, k, cx=48):
    X = lambda v: f'{cx+(float(v)-cx)*k:.2f}'.rstrip('0').rstrip('.')
    W = lambda v: f'{float(v)*k:.2f}'.rstrip('0').rstrip('.')
    n = {'M':2,'L':2,'T':2,'C':6,'S':4,'Q':4,'H':1,'V':1,'A':7,'Z':0}
    def path(m):
        out = ''
        for c, a in re.findall(r'([A-Za-z])([^A-Za-z]*)', m[1]):
            v = re.findall(r'-?(?:\d+\.?\d*|\.\d+)', a); u = c.upper(); F = X if c.isupper() else W
            assert u == 'Z' or len(v) % n[u] == 0, (c, a)
            for i, x in enumerate(v):
                j = i % n[u]
                if u == 'A': v[i] = W(x) if j == 0 else F(x) if j == 5 else x
                elif u == 'H' or (u != 'V' and j % 2 == 0): v[i] = F(x)
            out += c + ' '.join(v)
        return f' d="{out}"'
    s = re.sub(r' d="([^"]*)"', path, s)
    s = re.sub(r' cx="([^"]*)"', lambda m: f' cx="{X(m[1])}"', s)
    s = re.sub(r'(<ellipse[^>]*) rx="([^"]*)"', lambda m: f'{m[1]} rx="{W(m[2])}"', s)
    return re.sub(r'(<rect[^>]*) x="([^"]*)"([^>]*) width="([^"]*)"', lambda m: f'{m[1]} x="{X(m[2])}"{m[3]} width="{W(m[4])}"', s)
# From the makers' width and height, seen from the side the drawing shows.
for d, key, k in ((G,'eureka',.76),(G,'niche',.76),(G,'encore',.72),(G,'ek43',.74),(G,'grinder',.86),(G,'aergrind',.8),(G,'comandante',.88),(G,'hand-grinder',.84),
                  (M,'linea-micra',1.13),(M,'e61',.84),(M,'barista-express',.86),(M,'gaggia-classic',.9)):
    d[key] = wide(d[key], k)

ALL = {**A, **M, **T, **G, **K}

def svg_body(body, value):
    """Classes to attributes; `value(tone, kind)` gives the attribute text."""
    def one(m):
        fill, stroke, width = style(m[1])
        out = value(fill, 'fill')
        if stroke: out += value(stroke, 'stroke') + f' stroke-width="{width:g}"'
        return out.strip()
    return re.sub(r'class="([^"]*)"', one, re.sub(r'(\.\d*?[1-9])0+(?=\D)', r'\1', body))

def for_web(tone, kind):
    if tone is None: return ' fill="none"' if kind == 'fill' else ''
    if tone.startswith('#'): return f' {kind}="#000" {kind}-opacity=".16"'
    return f' {kind}="var(--{tone})"' if tone in ('crema', 'card') else f' {kind}="var(--pic-{tone})"'

def for_app(i):
    def v(tone, kind):
        if tone is None: return ' fill="none"' if kind == 'fill' else ''
        if tone.startswith('#'): return f' {kind}="#000000" {kind}-opacity="0.16"'
        return f' {kind}="{TONES[tone][i]}"'
    return v

def main():
    if '--app' in sys.argv:
        out = pathlib.Path(sys.argv[sys.argv.index('--app') + 1]); out.mkdir(parents=True, exist_ok=True)
        for k, b in ALL.items():
            for i, n in enumerate(('light', 'dark')):
                (out / f'{k}-{n}.svg').write_text(f'<svg xmlns="http://www.w3.org/2000/svg" width="96" height="96" viewBox="0 0 96 96"><g stroke-linejoin="round" stroke-linecap="round">{svg_body(b, for_app(i))}</g></svg>\n')
        print(len(ALL), 'pictures, light and dark, in', out); return
    (ROOT / 'crates/pull-domain/src/pictures.txt').write_text(''.join(f'{k}\t{svg_body(b, for_web)}\n' for k, b in ALL.items()))
    css = ROOT / 'static/pull.css'; s = css.read_text()
    tones = lambda i: ' '.join(f'--pic-{t}: {v[i]};' for t, v in TONES.items() if t not in ('crema', 'card'))
    block = f"""/* pictures: tones from design/pictures/pictures.py, don't edit here */
:root {{ {tones(1)} }}
:root[data-theme="light"] {{ {tones(0)} }}
@media (prefers-color-scheme: light) {{ :root:not([data-theme="dark"]) {{ {tones(0)} }} }}
/* pictures: end */"""
    s = re.sub(r'/\* pictures: tones.*?/\* pictures: end \*/', lambda _: block, s, flags=re.S) if '/* pictures: tones' in s else s.rstrip() + '\n\n' + block + '\n'
    css.write_text(s); print(len(ALL), 'pictures')

if __name__ == '__main__':
    main()
