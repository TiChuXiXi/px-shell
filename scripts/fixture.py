"""Local-only SSH/SFTP fixture for PX Shell tests and demo footage. No command execution."""
import asyncio
import math
import os
import tempfile
from pathlib import Path
import asyncssh

base=Path(os.environ.get('PX_FIXTURE',tempfile.mkdtemp())).resolve()
base.mkdir(exist_ok=True,parents=True)
root=base/'sftp'
root.mkdir(exist_ok=True)
for folder in ('config','backups','logs','www'):
    (root/folder).mkdir(exist_ok=True)
(root/'config'/'app.toml').write_text('[server]\nname = "Sky Station"\nport = 8080\n\n[logs]\nlevel = "info"\n',encoding='utf-8')
(root/'.profile').write_text('# hidden fixture file\n',encoding='utf-8')
(root/'status.txt').write_text('PX Shell test file. UTF-8. Hello world!\n',encoding='utf-8')
(root/'welcome.md').write_text('# Hello, pilot!\n\nWelcome to the floating islands.\n',encoding='utf-8')
def key(name):
    path=base/name
    if not path.exists():asyncssh.generate_private_key('ssh-ed25519').write_private_key(path)
    return asyncssh.read_private_key(path)
client_key=key("pilot-key")
class Server(asyncssh.SSHServer):
    def begin_auth(self,user):return True
    def password_auth_supported(self):return True
    def public_key_auth_supported(self):return True
    def validate_password(self,user,pw):return user=='pilot' and pw=='px-local-fixture'
    def validate_public_key(self,user,k):return user=='pilot' and k==client_key.convert_to_public()
tick=0
async def session(p):
    global tick
    if p.command:
        if 'ps -e -o pid=' in p.command:
            names=['postgres','nginx','redis-server','php-fpm','node','systemd','sshd','worker pool','星港网关']
            for i in range(91):
                cpu=(i*17+tick)%123/10 if i>0 else 134.8
                mem=(i*23)%50/10 if i!=1 else 9.6
                p.stdout.write(f'{804+i} {"sky" if i%3 else "root"} {"Sl" if i%4 else "R"} {cpu:.1f} {mem:.1f} {int(mem*83886)} 01:14:{i%60:02d} {names[i%len(names)]}\n')
            p.exit(0);return
        if 'du -kx' in p.command:
            p.stdout.write('20971520\t/usr\n16777216\t/var\n8388608\t/home\n4194304\t/opt\n50331648\t/\n')
            p.exit(0);return
        if '/proc/stat' not in p.command:
            p.exit(1);return
        tick+=1
        p.stdout.write(f'{5000+tick*300} {3500+tick*215+int(40*math.sin(tick))}\n8388608 {5203000+int(910000*math.sin(tick/2))}\n104857600 50331648\n{343434+432130*tick+int(330000*math.cos(tick))} {555000+114200*tick+int(125000*math.sin(tick))}\n{1157820+tick*3}\n0.32 0.24 0.18\nCOMMAND %CPU %MEM\nnginx 4.2 1.8\npostgres 3.1 8.6\nnode 2.7 2.2\nredis-server 1.1 0.9\nsshd 0.4 0.8\nsystemd 0.1 0.2\n')
        p.exit(0);return
    p.stdout.write('\x1b[1;36m  ╭─────────────────────────────────────╮\n  │  SKY STATION   /   SSH LAB          │\n  ╰─────────────────────────────────────╯\x1b[0m\n\n  Welcome to \x1b[1;33mPX Shell\x1b[0m   ·   local SSH demonstration\n  \x1b[90mLinux 6.8   x86_64    /    SFTP ready\x1b[0m\n\n')
    prompt=True
    while True:
        if prompt:p.stdout.write('\x1b[1;32mpilot@sky-station\x1b[0m:\x1b[36m~\x1b[0m$ ')
        try:s=await p.stdin.readline()
        except asyncssh.TerminalSizeChanged:
            prompt=False
            continue
        except asyncssh.BreakReceived:continue
        if not s or s.strip()=='exit':break
        prompt=True
        cmd=s.strip()
        answers={'overview':'设备  HPE CL2100 Gen10\n系统  Ubuntu 26.04.1 LTS · 7.0.0-48-generic\n校验  ABC · DEF — GH  终端  0123456789',
                 'ls':'\x1b[34mbackups/    config/    logs/    www/\x1b[0m    status.txt    welcome.md',
                 'pwd':'/','whoami':'pilot','uptime':'13:42:22 up 13 days, 9:37, 1 user, load average: 0.32, 0.24, 0.18',
                 'df -h':'Filesystem     Size  Used Avail Use% Mounted on\n/dev/vda1       80G   38G   42G  48% /\ntmpfs          4.0G  4.0M  4.0G   1% /run',
                 'uname -a && uptime':'Linux sky-station 6.8 x86_64 GNU/Linux\n13:42:22 up 13 days, 9:37, 1 user, load average: 0.32, 0.24, 0.18',
                 'free -h':'              total        used        free     available\nMem:          8.0Gi       3.1Gi       1.6Gi       4.9Gi',
                 'cat welcome.md':(root/'welcome.md').read_text(encoding='utf-8')}
        p.stdout.write(answers.get(cmd,'Local SSH fixture: '+cmd)+'\n')
    p.exit(0)
async def main():
    async with await asyncssh.create_server(Server,'127.0.0.1',22471,server_host_keys=[key("host-key")],
                 process_factory=session,sftp_factory=lambda ch:asyncssh.SFTPServer(ch,chroot=str(root))) as server:
        print('Fixture ready at 127.0.0.1:22471',base,flush=True)
        await server.wait_closed()
asyncio.run(main())
