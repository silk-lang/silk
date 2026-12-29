// Three files that call small functions of each other in loops, so that a link with -O2 joins their modules.
#include <stddef.h>
#include <stdint.h>

typedef struct { uint32_t *slots; size_t mask, used; } Set;
uint32_t mix(uint32_t value);
int set_has(const Set *set, uint32_t key);
int set_add(Set *set, uint32_t key);
Set set_new(size_t bits);
void set_free(Set *set);

typedef struct { int width, height; double *cells; } Grid;
double grid_at(const Grid *grid, int x, int y);
void grid_put(Grid *grid, int x, int y, double value);
Grid grid_new(int width, int height);
void grid_smooth(Grid *grid, int rounds);
double grid_sum(const Grid *grid);

int is_word(int letter);
size_t next_word(const char *text, size_t at, uint32_t *hash);
