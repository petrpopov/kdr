import pefile, re, sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent))
from kdr_env import RECON_DIR, env_dir
# Копия kdgame.exe в корпусе: $KDR_RECON_DIR/kdgame/bin/kdgame.exe (tools/kdr_env.py).
pe = pefile.PE(str(env_dir(RECON_DIR) / 'kdgame/bin/kdgame.exe'), fast_load=True)
base = pe.OPTIONAL_HEADER.ImageBase
rows=[]
for sec in pe.sections:
    name = sec.Name.rstrip(b'\x00').decode()
    if name not in ('.data','.rdata'): continue
    data = sec.get_data(); va = base + sec.VirtualAddress
    for m in re.finditer(rb'\|[A-Z]{1,4}\|[^\x00]{3,120}', data):
        rows.append((va+m.start(), m.group().decode('cp1251','replace')))
rows.sort()
PREFIX = {'F':'FixedEnemyNode','P':'PatrolEnemyNode','A':'AssaultEnemyNode',
          'FT':'FixedTechEnemyNode','PT':'PatrolTechEnemyNode','AT':'AssaultTechEnemyNode',
          'ABOT':'AdvertisingBotNode','TBOT':'TradingBotNode','RBOT':'RepairBotNode'}
out=[]
out.append('# Словарь состояний ИИ — снят из `kdgame.exe`, дословно\n')
out.append('_Сгенерировано `tools/gen_ai_state_strings.py` из образа (`.data`/`.rdata`), кодировка cp1251._\n')
out.append('Каждая строка — **отдельная ветка кода**, которую автор движка подписал сам. Это не наша\n'
           'реконструкция: узел печатает эту строку ровно в той ветке, где меняет состояние.\n'
           'Поэтому список работает как спецификация поведения — сверяться с ним дешевле, чем\n'
           'перечитывать псевдокод.\n')
out.append('| префикс | класс узла | vtable |\n|---|---|---|')
VT = {'F':'0x695BA0','P':'0x6960B8','A':'0x69688C','FT':'0x696E78','PT':'0x69709C',
      'AT':'0x6974AC','ABOT':'0x695434','TBOT':'0x69545C','RBOT':'0x695484'}
for k,v in PREFIX.items():
    out.append(f'| `|{k}|` | `{v}` | `{VT[k]}` |')
out.append('')
cur=None
for va,s in rows:
    pref = s.split('|')[1]
    if pref != cur:
        cur = pref
        out.append(f'\n## `|{pref}|` — `{PREFIX.get(pref,"?")}`\n')
        out.append('| адрес | строка |\n|---|---|')
    out.append(f'| `0x{va:06X}` | {s} |')
out.append('')
open('crates/kdgame/recon/AI-STATE-LOG-STRINGS.md','w').write('\n'.join(out))
print(f'{len(rows)} строк записано')
