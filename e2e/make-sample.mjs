// Generates a sample agenda folder dated around today (for e2e tests and screenshots).
// Usage: node make-sample.mjs <dir> [YYYY-MM-DD]
import fs from 'node:fs';
import path from 'node:path';

const dir = process.argv[2];
if (!dir) throw new Error('missing directory');
const base = process.argv[3] ? new Date(process.argv[3] + 'T12:00:00') : new Date();
const p2 = (n) => String(n).padStart(2, '0');
const day = (k) => {
  const d = new Date(base.getFullYear(), base.getMonth(), base.getDate() + k);
  return `${d.getFullYear()}-${p2(d.getMonth() + 1)}-${p2(d.getDate())}`;
};
// Monday of the current week
const dow = (base.getDay() + 6) % 7;
const wk = (k) => day(k - dow);
const write = (rel, text) => {
  const f = path.join(dir, rel);
  fs.mkdirSync(path.dirname(f), { recursive: true });
  fs.writeFileSync(f, text);
};
fs.rmSync(dir, { recursive: true, force: true });
write('calendars/personal.md', '---\ntitle: Personal\ncolor: "#6d5dfc"\nalarm: [15m]\n---\n');
write('calendars/work.md', '---\ntitle: Work\ncolor: "#2f7cf6"\n---\n');
write('calendars/health.md', '---\ntitle: Health\ncolor: "#e0467c"\nalarm: [1h]\n---\n');
write('calendars/study.md', '---\ntitle: Study\ncolor: "#14a37f"\n---\n');
const ev = (slug, f, body = '') => {
  const m = f.start.slice(0, 7);
  const lines = Object.entries(f).map(([k, v]) => `${k}: ${Array.isArray(v) ? '[' + v.join(', ') + ']' : v}`);
  write(`events/${m}/${slug}.md`, `---\n${lines.join('\n')}\n---\n${body}`);
};
ev('algorithms', { title: 'Algorithms lecture', start: `${wk(0)} 08:30`, end: `${wk(0)} 10:30`, calendar: 'study', location: 'Room B', repeat: 'FREQ=WEEKLY;BYDAY=MO,TH' });
ev('math-lab', { title: 'Linear algebra lab', start: `${wk(1)} 10:00`, end: `${wk(1)} 12:00`, calendar: 'study', location: 'Room 204', repeat: 'FREQ=WEEKLY;BYDAY=TU' });
ev('gym', { title: 'Gym', start: `${wk(1)} 18:30`, end: `${wk(1)} 20:00`, calendar: 'personal', location: 'Fitness Club', repeat: 'FREQ=WEEKLY;BYDAY=TU', tags: ['sport'] });
ev('dentist', { title: 'Dentist', start: `${wk(4)} 14:00`, end: `${wk(4)} 15:00`, calendar: 'health', location: 'Clinic', tags: ['health'] }, 'Bring insurance card.\n');
ev('design-review', { title: 'Design review', start: `${wk(2)} 14:00`, end: `${wk(2)} 15:30`, calendar: 'work', location: 'Video call' });
ev('lunch', { title: 'Lunch with Alex', start: `${wk(2)} 12:15`, end: `${wk(2)} 13:30`, calendar: 'personal', location: 'Bistro' });
ev('project-sync', { title: 'Project sync', start: `${wk(2)} 14:30`, end: `${wk(2)} 15:00`, calendar: 'work' });
ev('standup', { title: 'Standup', start: `${wk(0)} 11:00`, end: `${wk(0)} 11:15`, calendar: 'work', repeat: 'FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR' });
ev('concert', { title: 'Concert', start: `${wk(5)} 20:30`, end: `${wk(5)} 23:00`, calendar: 'personal', location: 'Downtown Hall' });
ev('weekend-trip', { title: 'Weekend by the sea', start: wk(12), end: wk(13), calendar: 'personal' });
ev('finals', { title: 'Finals week', start: wk(15), end: wk(19), calendar: 'study' });
ev('mom-birthday', { title: "Mom's birthday", start: day(9), calendar: 'personal', repeat: 'FREQ=YEARLY' });
ev('review-session', { title: 'Deep work session', start: `${wk(6)} 10:00`, end: `${wk(6)} 12:30`, calendar: 'study' });
ev('doctor', { title: 'Doctor checkup', start: `${wk(8)} 09:15`, end: `${wk(8)} 09:45`, calendar: 'health' });
ev('game-night', { title: 'Board game night', start: `${wk(10)} 19:30`, end: `${wk(10)} 23:30`, calendar: 'personal' });
const task = (slug, f, body = '') => {
  const lines = Object.entries(f).map(([k, v]) => `${k}: ${Array.isArray(v) ? '[' + v.join(', ') + ']' : v}`);
  write(`tasks/${slug}.md`, `---\n${lines.join('\n')}\n---\n${body}`);
};
task('report', { title: 'Submit internship report', status: 'doing', due: day(1), priority: 'high', tags: ['work'] }, '- [x] outline\n- [ ] proofread\n');
task('problem-set', { title: 'Probability problem set', status: 'todo', due: day(3), tags: ['study'] });
task('rent', { title: 'Pay rent', status: 'todo', due: day(-1), priority: 'high', repeat: 'FREQ=MONTHLY' });
task('groceries', { title: 'Weekly groceries', status: 'todo', due: day(0) });
task('bike', { title: 'Fix bicycle tire', status: 'waiting' });
task('reading', { title: 'Read Designing Data-Intensive Apps', status: 'todo', priority: 'low' });
task('enrollment', { title: 'Semester registration', status: 'done', done_at: `${day(-2)} 10:00` });
task('insurance', { title: 'Send health insurance form', status: 'todo', due: day(6) });
console.log('Sample folder:', dir);
