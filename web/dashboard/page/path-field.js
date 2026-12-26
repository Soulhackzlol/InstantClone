// - Paths on the page ---------------------------------
// The dashboard is often on stream, and a full path says who you are (your
// Windows user name) and where things are. So a path shows as its last parts.
// `parts`: how many of them. A relative path gives nothing away.
function shortPath(path, parts = 1){
  const text = String(path || '');
  if (!/^([a-z]:|[\\/]|~|%)/i.test(text)) return text;
  const steps = text.split(/[\\/]+/).filter(Boolean);
  if (/^(~|%.*%)$/.test(steps[0])) steps.shift();
  else {
    if (/^[a-z]:$/i.test(steps[0])) steps.shift();
    // C:\Users\<name> and /home/<name>: never the name itself.
    if (/^(users|home)$/i.test(steps[0] || '')) steps.splice(0, 2);
  }
  const slash = text.includes('\\') ? '\\' : '/';
  return ['…', ...steps.slice(-parts)].join(slash);
}
// A field that holds a path (.path-field): its short form covers it until it
// is clicked to be changed, and again once it is left.
function coverPath(input){
  const cover = input.parentElement.querySelector('.path-short'), short = shortPath(input.value);
  const covered = short !== input.value;
  cover.textContent = short;
  cover.hidden = !covered;
  input.hidden = covered;
}
function uncoverPath(cover){
  const input = cover.parentElement.querySelector('input');
  cover.hidden = true;
  input.hidden = false;
  input.focus();
}
document.querySelectorAll('.path-field input').forEach(input => input.addEventListener('blur', () => coverPath(input)));
