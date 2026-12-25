// Mock of the phone commands (same names / shapes as crates/hex-app/src/phone.rs).
// Flags in the hash: #...&phon (on, two phones), &phqr (on, none yet: the code shows), &phpublic / &phnone / &phbusy (on, but not reachable), &phonepair (a phone comes in after a moment), &phonehere (a phone has the page open), &phnote (after a moment the note on page/1 is written on a phone, &phnote=0: taken away again).

const H = location.hash;
const flag = (f) => new RegExp('&' + f + '(&|=|$)').test(H);

export function makePhoneCommands({ emit, NOW, notes }) {
  const net = flag('phpublic') ? 'public' : flag('phnone') ? 'none' : flag('phbusy') ? 'busy' : 'on';
  let enabled = net !== 'on' || flag('phon') || flag('phqr') || flag('phonepair') || flag('phonehere');
  let code = null;
  let devices = flag('phon') ? [{ id: 'a1', name: 'iPhone', seen: NOW - 60, here: true, answers: true }, { id: 'b2', name: 'Pixel 8', seen: NOW - 3 * 86400, here: false, answers: false }] : [];
  const win = !/&(macos|linux|deck)/.test(H);
  const status = () => ({
    enabled, active: flag('phonehere'), net: enabled ? net : 'off', knowsPublic: win, networkSettings: win,
    ...(enabled ? { addresses: net === 'on' ? ['192.168.1.20:47815'] : [], ...(code ? { code: { code, left: 170 } } : {}), devices, full: devices.length >= 8 } : {}),
  });
  if (flag('phonepair')) setTimeout(() => { code = null; devices = [{ id: 'c3', name: 'iPhone', seen: NOW, here: true, answers: false }]; emit('phone-changed', { active: true, paired: 'iPhone' }); }, 2500);
  if (flag('phnote')) {
    const write = (text) => { const id = Object.keys(notes)[0]; notes[id] = text; emit('phone-note', id); };
    setTimeout(write, 2000, 'Written on the phone: the key is behind the second waterfall');
    if (/&phnote=0/.test(H)) setTimeout(write, 4000, '');
  }
  return {
    phone_status: status,
    phone_set_enabled: ({ enabled: on }) => { enabled = on; code = null; return status(); },
    phone_code: ({ show }) => { code = show && enabled ? 'K7M2XQ4D' : null; return status(); },
    phone_remove: ({ id }) => { devices = devices.filter((d) => d.id !== id); return status(); },
    phone_here: () => (enabled ? devices.filter((d) => d.here).map(({ id, name }) => ({ id, name })) : []),
    phone_answers: ({ id, on }) => { devices = devices.map((d) => (d.id === id ? { ...d, answers: on } : d)); return status(); },
    phone_report: () => null,
    phone_network_settings: () => null,
  };
}
