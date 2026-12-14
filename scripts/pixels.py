"""Original PX Shell sprites and scenery. Run from the root with Pillow."""
import math, random
from PIL import Image, ImageDraw
from pathlib import Path
out=Path("assets")
out.mkdir(exist_ok=True)
def start(w,h,bg=None):
    global im,d
    im=Image.new('RGBA',(w,h),bg)
    d=ImageDraw.Draw(im)
def rect(x,y,w,h,c):
    if w>0 and h>0:d.rectangle((x,y,x+w-1,y+h-1),fill='#'+c)
def disk(x,y,r,c):
    d.ellipse((x-r,y-r,x+r,y+r),fill='#'+c)
def line(x,y,X,Y,c):d.line((x,y,X,Y),fill='#'+c)
def save(name,s=4):
    im.resize((im.width*s,im.height*s),Image.Resampling.NEAREST).save(out/(name+'.png'),optimize=True)
def star(x,y,c):
    rect(x-1,y,3,1,c);rect(x,y-2,1,5,c)
def interp(a,b,t):
    return ''.join('%02x'%round(int(a[i:i+2],16)*(1-t)+int(b[i:i+2],16)*t) for i in range(0,6,2))
def sky(h,colors,width):
    for y in range(h):
        k=y*(len(colors)-1)/h
        i=int(k)
        rect(0,y,width,1,interp(colors[i],colors[i+1],k-i))
rand=random.randint
def ridge(w,base,amp,color,step):
    y=base
    for x in range(0,w+step,step):
        b=base+rand(-amp,amp)
        for i in range(step):
            yy=round(y+(b-y)*i/step+rand(-1,1))
            rect(x+i,yy,1,180,color)
        y=b
def pine(x,y,h,c,l):
    rect(x,y-h,1,h,c)
    for j in range(3,h-1):
        a=int(j*.23*(.65+.35*((j%5)/4)))
        rect(x-a,y-h+j,2*a+1,1,c)
        if j%4==0:rect(x-a,y-h+j,max(1,a//2),1,l)
def sprite(pattern,x,y,palette,scale=1):
    for j,row in enumerate(pattern.strip().split()):
        for i,k in enumerate(row):
            if k in palette:rect(x+i*scale,y+j*scale,scale,scale,palette[k])
cat="""
..##........##..
.#ww#......#ww#.
.#wpw######wpw#.
.#wwwwwwwwwwww#.
#wwwwwwwwwwwwww#
#www##wwww##www#
#www##wwww##www#
#wpwww#ww#wwwpw#
.#wwwww##wwwww#.
..#ssssssssss#..
.#pppppppppppp#.
.p##p#wwwwww##..
pp#ps#wwwwwwsw#.
..###ww#ww#www#.
..#wwws#ss#sww#.
...###########..
"""
catpal={'#':'191833','w':'fff6da','p':'ff7069','s':'d0b2c2'}
def sakura(x,y,r,colors):
    for i in range(19):
        xx=x+rand(-r,r); yy=y+rand(-r//2,r//2)
        rr=rand(r//4,r//2)
        disk(xx,yy,rr,colors[0])
        disk(xx-1,yy-1,rr-1,colors[1])
        rect(xx-1,yy-rr,rr,1,colors[2])
        if rand(0,1):rect(xx-rr,yy-1,2,1,colors[2])
def house(x,y,w,h):
    rect(x,y,w,h,'2c2246')
    rect(x+2,y+1,w-4,h-2,'a34b57')
    for i in range(0,h-2,3):rect(x+1,y+i,w-2,1,'693556')
    for i in range(x+3,x+w-5,7):
        rect(i-1,y+1,7,h-3,'3a2544');rect(i,y+3,5,h-6,'ff954c')
        rect(i,y+4,5,h-8,'ffe28c');rect(i+2,y+3,1,h-6,'d06047')
        rect(i,y+h//2,5,1,'a74545')
    for j in range(8):
        a=8-j
        rect(x-a,y-1-j,w+a*2,2,['221c3a','442844','ff8664','342448','5b3e66','403359','5b436f','ad587a'][j])
        if j>2:
            for i in range(x-a,x+w+a,4):rect(i,y-1-j,1,1,'362644')
    rect(x,y-9,w,1,'fda777')
    for i in [x-9,x+w+7]:
        rect(i,y-4,2,4,'312342');rect(i,y-5,2,1,'ffad7d')
    for i in [x-4,x+w+3]:
        rect(i,y+1,1,8,'402743');rect(i-1,y+4,3,5,'ff5559');rect(i,y+5,1,3,'ffed92')
def island(x,y,w,c,a,water):
    for i in range(-w,w):
        h=int((w-abs(i))*.56+rand(2,6)+3*math.sin(i/2))
        rect(x+i,y,1,h,c)
        rect(x+i,y-1,1,rand(1,4),a)
    if water:
        for i in range(3):
            rect(x-4+i,y+2,1,52,water)
            for j in range(5):rect(x-4+i,y+rand(4,55),1,rand(1,3),'ffdfd2')
def scene(idx):
    random.seed(138)
    colors,far,mid,close,cloud,light,water,leaf=[
    (['282052','664698','e57498','ffae80','ffda97'],'ce7399','8b548e','513e78','eb8398','ffc396','6de2e7',['9e365d','ef5f83','ffae9e']),
    (['123d69','187ba6','56c9cf','b2e4c7','ffefb9'],'72b7ba','498da8','305379','90dedc','ffefd1','56edf0',['307b74','65c985','c4ee84']),
    (['101838','1c2c65','364aa0','756cbe','e68bb4'],'7966ac','52468c','2c2d63','7967b3','e2a7dc','73bdfa',['4e3987','9564d5','f695cd'])][idx]
    start(420,100)
    sky(91,colors,420)
    for _ in range(138):
        x=rand(0,419);y=rand(0,58)
        rect(x,y,1,1,random.choice([light,'ffefd0','a699dd']))
    for x,y in [(13,19),(45,9),(172,15),(213,38),(250,8),(281,26),(377,14),(266,48)]:
        star(x,y,'fff6cf')
    for x,y in [(232,10),(186,28),(394,19)]:
        for i in range(17):rect(x-i,y+i//2,2,1,interp(mid,'fff5de',i/16))
    for r,c in [(24,interp(colors[2],light,.22)),(20,interp(colors[2],light,.4)),(17,light),(16,'fff7ce')]:
        disk(256,45,r,c)
    if idx==2:disk(262,40,13,colors[1])
    for i in range(40):
        x=rand(-10,419);y=rand(32,73)
        if x<188 and y<57:continue
        a=rand(6,37)
        rect(x,y,a,1,light)
        if i%3:
            for j in range(3):
                w=rand(3,a);h=rand(1,4)
                rect(x+rand(0,a//2),y-h,w,h,cloud)
                rect(x+1,y-h-1,w//2,1,light)
    ridge(420,74,12,far,23)
    ridge(420,80,12,mid,20)
    island(204,59,15,mid,close,water)
    for x in [197,199,203,211]:pine(x,58,rand(6,13),close,leaf[0])
    island(160,72,7,mid,close,None)
    island(394,47,12,close,mid,water)
    for x in [390,396]:pine(x,47,11,close,leaf[1])
    for x in [171,175,181,222,227,273]:
        y=rand(42,64)
        line(x-2,y-1,x,y+1,close);line(x,y+1,x+2,y-1,close)
    ridge(420,95,8,close,15)
    for x in list(range(0,55,3))+list(range(116,169,4))+list(range(375,420,4)):
        pine(x,98,rand(8,22),close,mid)
    island(326,76,62,'241d40','583864',None)
    for i in range(72):
        x=rand(270,382)
        rect(x,rand(80,98),rand(1,3),rand(2,17),random.choice(['442953','68355c','322447']))
    for x in [281,282,283,285,289,290,291,292]:
        rect(x,78,1,26,water if x%3 else '419ed0')
        rect(x,rand(79,97),1,4,'e0ffff')
    for i in range(273,390,4):rect(i,75,4,rand(2,5),leaf[1]);rect(i,74,4,1,leaf[2])
    for i in range(269,388,7):rect(i,68,1,7,'342042')
    rect(269,69,119,1,'342042')
    for x in [296,302,352,380,361]:pine(x,74,rand(19,35),'241d3c','403263')
    for x in [368,304]:
        rect(x,53,3,22,'281e3a')
        line(x,64,x-10,55,'281e3a')
        sakura(x,52,11,leaf);sakura(x-9,59,6,leaf)
    rect(328,14,1,33,'362042')
    rect(327,13,3,2,'fff1b7')
    for i in range(13):
        rect(329+i,16+int(1.6*math.sin(i/3)),1,6-i//5,'ff5260')
        rect(329+i,16+int(1.6*math.sin(i/3)),1,1,'ffbb76')
    house(320,32,17,10);house(314,48,29,12);house(309,64,39,11)
    rect(322,65,10,10,'33243e');rect(324,66,6,9,'ffc267')
    rect(327,66,1,9,'5b2e45')
    rect(307,74,45,2,'402344')
    for i in range(3): rect(320-i,75+i*2,14+2*i,2,'af6166' if i%2 else 'e98a67')
    for i in [275,352]:
        rect(i,54,2,22,'38213e');rect(i-2,52,6,5,'3a2841');rect(i-1,53,4,3,'ffd370');rect(i-2,51,5,1,'ff6961')
    sprite(cat,284,59,catpal)
    for x in [0,5,10,407,411,419,403]:
        pine(x,105,rand(22,45),'1e1c3d','312550')
    for x in [0,17,393,415,372]:
        sakura(x,98,13,['191838','332044','713452'])
    for i in range(60):
        x=rand(257,419);y=rand(23,90)
        if not 307<x<350:rect(x,y,2,1,leaf[2])
    save('sky'+str(idx))
for i in range(3):scene(i)
letters={'P':['11110','11001','11001','11110','11000','11000','11000'],
'X':['110011','110011','011110','001100','011110','110011','110011'],
'S':['011111','110000','110000','011110','000011','000011','111110'],
'H':['110011','110011','110011','111111','110011','110011','110011'],
'E':['11111','11000','11000','11110','11000','11000','11111'],
'L':['11000']*6+['11111']}
def word():
    start(107,23)
    for ox,oy,c in [(1,4,'211c42'),(-1,2,'211c42'),(0,-1,'211c42'),(0,3,'203151'),(0,2,'268e9e'),(0,0,None)]:
        x=2
        for k in 'PX SHELL':
            if k==' ':x+=5;continue
            for y,row in enumerate(letters[k]):
                for i,a in enumerate(row):
                    if a=='1':rect(ox+x+i*2,oy+2+y*2,2,2,c or (('92ffeb' if y<4 else '5ceace') if x<30 else ('fff7de' if y<4 else 'ffe2b0')))
            x+=len(row)*2+2
    save('word')
word()
start(18,18);sprite(cat,1,1,catpal);save('cat',6)
im.resize((256,256),Image.Resampling.NEAREST).save(out/'px.ico',sizes=[(16,16),(32,32),(48,48),(64,64),(128,128),(256,256)])
start(94,49)
random.seed(67)
for _ in range(36):rect(rand(0,93),rand(0,38),1,1,'6b6e9a')
star(19,15,'ffcd8b');star(81,10,'ffcd8b')
ridge(94,35,9,'383662',11)
ridge(94,40,7,'28284d',9)
for x in [0,9,12,20,28,72,76,85,91,94]:
    pine(x,49,rand(10,32),'101527','252842')
rect(0,44,94,5,'111527')
sprite(cat,38,19,catpal)
rect(35,34,21,10,'17152e');rect(36,35,19,8,'665f97')
rect(39,44,24,1,'9f9ac4');rect(44,37,3,3,'8ff5da')
rect(57,40,4,4,'e6756d');rect(57,39,4,1,'ffdeb3')
save('camp')
start(46,32)
for x,y in [(4,16),(32,4),(39,13),(13,5)]:star(x,y,'ffdb81')
rect(8,13,30,16,'1c1835');rect(10,10,26,18,'191931')
rect(11,12,24,15,'b85244');rect(10,14,26,5,'ffb952')
rect(11,13,24,2,'ffde8e');rect(11,20,24,2,'70354d')
rect(11,24,24,2,'f17f44')
for x in [13,30]:rect(x,12,3,15,'ffce67');rect(x,15,3,3,'ffe49a')
rect(19,18,8,7,'763950');rect(20,18,6,6,'ffe486');rect(22,20,2,3,'6e3850')
save('chest')
icons={
'home':'....x..../...xxx.../..xxxxx../xxxxxxxxx/.xxxxxxx./.xx...xx./.xx...xx./.xx...xx.',
'server':'xxxxxxxxx/x.......x/x.x..xx.x/xxxxxxxxx/........./xxxxxxxxx/x.x..xx.x/x.......x/xxxxxxxxx',
'star':'....x..../...xxx.../...xxx.../xxxxxxxxx/.xxxxxxx./..xxxxx../..xxxxx../.xxx.xxx./.x.....x.',
'cmd':'xxxxxxxxx/x.......x/x.x.....x/x..x....x/x...x...x/x..x....x/x.x..xx.x/x.......x/xxxxxxxxx',
'folder':'xxxx...../x...xxxxx/x.......x/xxxxxxxxx/x.......x/x.......x/x.......x/xxxxxxxxx',
'gear':'...xxx.../.x.xxx.x./xxxxxxxxx/.xx...xx./xxx.x.xxx/.xx...xx./xxxxxxxxx/.x.xxx.x./...xxx...',
'key':'.....xxx./....xx.xx/....x...x/....xx.xx/...xxxxx./..xx...../.xxxx..../xxx....../xx.......',
'plus':'....x..../....x..../....x..../....x..../xxxxxxxxx/....x..../....x..../....x..../....x....',
'find':'.xxxx..../x....x.../x....x.../x....x.../x....x.../.xxxxx.../.....xx../......xx./.......xx',
'edit':'......xx./.....x.xx/....x.x.x/...x.x.x./..x...x../.x...x.../x...x..../x..x...../xxx......',
'book':'.xxxxxxx./xx.....x./xx.xxx.x./xx.....x./xx.xxx.x./xx.....x./xxxxxxxx./x......../.xxxxxxx.',
'clock':'..xxxxx../.x.....x./x...x...x/x...x...x/x...xxx.x/x.......x/x.......x/.x.....x./..xxxxx..',
'link':'....xxxx./...xx..xx/...x....x/....xx..x/..xxxxx../x..xx..../x....x.../xx..xx.../.xxxx....',
'upload':'....x..../...xxx.../..x.x.x../.x..x..x./....x..../....x..../x.......x/x.......x/xxxxxxxxx',
'down':'....x..../....x..../.x..x..x./..x.x.x../...xxx.../....x..../x.......x/x.......x/xxxxxxxxx',
'file':'xxxxxx.../x....xx../x....xxx./x......x./x.xxxx.x./x......x./x.xxx..x./x......x./xxxxxxxx.',
'pulse':'...x...../...x...../..xxx..../..x.x..x./xxx.x.x.x/....x.x../....xxx../.....x.../.....x...',
}
for name,pattern in icons.items():
    start(9,9)
    sprite(pattern.replace('/','\n'),0,0,{'x':{'star':'ffcb78','folder':'ffbe76','key':'ffba81','cmd':'76e5cc','pulse':'7ee0b8','book':'e7a7fc','clock':'9cb8ff','server':'a7afff','home':'76e5cc'}.get(name,'b4bfdd')})
    save(name,6)
