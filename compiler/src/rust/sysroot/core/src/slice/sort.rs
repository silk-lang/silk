//! Unstable pattern-defeating quicksort / heapsort / insertion sort for `[T]`.

use crate::cmp::Ordering;
use crate::mem;
use crate::ops::FnMut;

#[inline]
fn insertion_sort<T, F>(v: &mut [T], is_less: &mut F)
where
    F: FnMut(&T, &T) -> bool,
{
    let len = v.len();
    let mut i = 1usize;
    while i < len {
        let mut j = i;
        while j > 0 && is_less(&v[j], &v[j - 1]) {
            v.swap(j, j - 1);
            j -= 1;
        }
        i += 1;
    }
}

fn sift_down<T, F>(v: &mut [T], mut node: usize, is_less: &mut F)
where
    F: FnMut(&T, &T) -> bool,
{
    let len = v.len();
    loop {
        let mut child = 2 * node + 1;
        if child >= len {
            break;
        }
        if child + 1 < len && is_less(&v[child], &v[child + 1]) {
            child += 1;
        }
        if !is_less(&v[node], &v[child]) {
            break;
        }
        v.swap(node, child);
        node = child;
    }
}

/// In-place `O(n log n)` worst-case heapsort fallback.
pub fn heapsort<T, F>(v: &mut [T], is_less: &mut F)
where
    F: FnMut(&T, &T) -> bool,
{
    let len = v.len();
    if len <= 1 {
        return;
    }
    let mut start = len / 2;
    while start > 0 {
        start -= 1;
        sift_down(v, start, is_less);
    }
    let mut end = len;
    while end > 1 {
        end -= 1;
        v.swap(0, end);
        sift_down(&mut v[..end], 0, is_less);
    }
}

#[inline]
fn sort3<T, F>(v: &mut [T], a: usize, b: usize, c: usize, is_less: &mut F)
where
    F: FnMut(&T, &T) -> bool,
{
    if is_less(&v[b], &v[a]) {
        v.swap(a, b);
    }
    if is_less(&v[c], &v[b]) {
        v.swap(b, c);
        if is_less(&v[b], &v[a]) {
            v.swap(a, b);
        }
    }
}

fn choose_pivot<T, F>(v: &mut [T], is_less: &mut F) -> usize
where
    F: FnMut(&T, &T) -> bool,
{
    let len = v.len();
    let mid = len / 2;
    if len >= 128 {
        let s = len / 8;
        sort3(v, 0, s, s * 2, is_less);
        sort3(v, mid - s, mid, mid + s, is_less);
        sort3(v, len - 1 - s * 2, len - 1 - s, len - 1, is_less);
        sort3(v, s, mid, len - 1 - s, is_less);
    } else {
        sort3(v, 0, mid, len - 1, is_less);
    }
    mid
}

fn partition<T, F>(v: &mut [T], pivot_idx: usize, is_less: &mut F) -> (usize, bool)
where
    F: FnMut(&T, &T) -> bool,
{
    let len = v.len();
    v.swap(0, pivot_idx);
    let mut l = 1usize;
    let mut r = len;
    let mut was_partitioned = true;

    loop {
        while l < r && is_less(&v[l], &v[0]) {
            l += 1;
        }
        while l < r && !is_less(&v[r - 1], &v[0]) {
            r -= 1;
        }
        if l >= r {
            break;
        }
        was_partitioned = false;
        r -= 1;
        v.swap(l, r);
        l += 1;
    }

    let pivot_pos = l - 1;
    v.swap(0, pivot_pos);
    (pivot_pos, was_partitioned)
}

fn partition_equal<T, F>(v: &mut [T], is_less: &mut F) -> usize
where
    F: FnMut(&T, &T) -> bool,
{
    let len = v.len();
    let mut l = 1usize;
    let mut r = len;
    loop {
        while l < r && !is_less(&v[0], &v[l]) {
            l += 1;
        }
        while l < r && is_less(&v[0], &v[r - 1]) {
            r -= 1;
        }
        if l >= r {
            break;
        }
        r -= 1;
        v.swap(l, r);
        l += 1;
    }
    l
}

fn recurse<T, F>(mut v: &mut [T], is_less: &mut F, mut pred_exists: bool, mut limit: u32)
where
    F: FnMut(&T, &T) -> bool,
{
    const MAX_INSERTION: usize = 20;
    loop {
        let len = v.len();
        if len <= MAX_INSERTION {
            insertion_sort(v, is_less);
            return;
        }
        if limit == 0 {
            heapsort(v, is_less);
            return;
        }

        let pivot_idx = choose_pivot(v, is_less);
        let (mid, _) = partition(v, pivot_idx, is_less);

        // If many elements are equal to `v[mid]`, partition equal elements out cleanly
        let _ = pred_exists;
        if mid == 0 {
            let eq_end = partition_equal(v, is_less);
            v = &mut v[eq_end..];
            pred_exists = true;
            continue;
        }

        let (left, right) = v.split_at_mut(mid);
        let right = &mut right[1..];

        let left_len = left.len();
        let right_len = right.len();
        if left_len < len / 8 || right_len < len / 8 {
            limit -= 1;
        }

        if left_len < right_len {
            recurse(left, is_less, pred_exists, limit);
            v = right;
            pred_exists = true;
        } else {
            recurse(right, is_less, true, limit);
            v = left;
        }
    }
}

/// Sorts the slice without preserving order of equal elements (`O(n log n)` worst case).
pub fn quicksort<T, F>(v: &mut [T], mut is_less: F)
where
    F: FnMut(&T, &T) -> bool,
{
    if mem::size_of::<T>() == 0 {
        return;
    }
    let len = v.len();
    if len <= 1 {
        return;
    }
    let limit = (usize::BITS - len.leading_zeros()) * 2;
    recurse(v, &mut is_less, false, limit);
}

/// Partition index selection (`select_nth_unstable_by`).
pub fn select_nth_by<'a, T, F>(
    mut v: &'a mut [T],
    mut index: usize,
    mut compare: F,
) -> (&'a mut [T], &'a mut T, &'a mut [T])
where
    F: FnMut(&T, &T) -> Ordering,
{
    if index >= v.len() {
        panic!("partition_at_index index {} greater than length of slice {}", index, v.len());
    }
    let ptr = v.as_mut_ptr();
    let total_len = v.len();
    let mut base = 0usize;

    let mut is_less = |a: &T, b: &T| matches!(compare(a, b), Ordering::Less);
    loop {
        let len = v.len();
        if len <= 16 {
            insertion_sort(v, &mut is_less);
            let target = base + index;
            return unsafe {
                (
                    crate::slice::from_raw_parts_mut(ptr, target),
                    &mut *ptr.add(target),
                    crate::slice::from_raw_parts_mut(ptr.add(target + 1), total_len - target - 1),
                )
            };
        }
        let pivot_idx = choose_pivot(v, &mut is_less);
        let (mid, _) = partition(v, pivot_idx, &mut is_less);
        if index < mid {
            v = &mut v[..mid];
        } else if index > mid {
            v = &mut v[mid + 1..];
            base += mid + 1;
            index -= mid + 1;
        } else {
            let target = base + mid;
            return unsafe {
                (
                    crate::slice::from_raw_parts_mut(ptr, target),
                    &mut *ptr.add(target),
                    crate::slice::from_raw_parts_mut(ptr.add(target + 1), total_len - target - 1),
                )
            };
        }
    }
}
