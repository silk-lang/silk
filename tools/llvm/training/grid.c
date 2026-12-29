#include "parts.h"
#include <stdlib.h>
#include <string.h>

double grid_at(const Grid *grid, int x, int y) {
  if (x < 0 || y < 0 || x >= grid->width || y >= grid->height) return 0;
  return grid->cells[(size_t)y * (size_t)grid->width + (size_t)x];
}

void grid_put(Grid *grid, int x, int y, double value) {
  if (x >= 0 && y >= 0 && x < grid->width && y < grid->height) {
    grid->cells[(size_t)y * (size_t)grid->width + (size_t)x] = value;
  }
}

Grid grid_new(int width, int height) {
  Grid grid = {width, height, calloc((size_t)width * (size_t)height, sizeof(double))};
  if (!grid.cells) abort();
  return grid;
}

void grid_smooth(Grid *grid, int rounds) {
  Grid next = grid_new(grid->width, grid->height);
  size_t size = (size_t)grid->width * (size_t)grid->height * sizeof(double);
  for (int round = 0; round < rounds; round++) {
    for (int y = 0; y < grid->height; y++) {
      for (int x = 0; x < grid->width; x++) {
        double around = grid_at(grid, x - 1, y) + grid_at(grid, x + 1, y) + grid_at(grid, x, y - 1) + grid_at(grid, x, y + 1);
        grid_put(&next, x, y, grid_at(grid, x, y) * 0.5 + around * 0.125);
      }
    }
    memcpy(grid->cells, next.cells, size);
  }
  free(next.cells);
}

double grid_sum(const Grid *grid) {
  double sum = 0;
  for (size_t i = 0; i < (size_t)grid->width * (size_t)grid->height; i++) sum += grid->cells[i];
  return sum;
}
