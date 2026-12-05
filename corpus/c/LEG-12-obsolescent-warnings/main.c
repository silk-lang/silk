/* C23 6.11.5: storage-class specifier not first is obsolescent (warn, not reject). */
int static obs_counter = 1;

/* C23 7.33.15: _Noreturn is obsolescent in favor of [[noreturn]]. */
_Noreturn void obs_halt(void);

int read_obs(void) {
  return obs_counter;
}
