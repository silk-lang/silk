unsigned char a[] = {
#embed "data.bin" limit(2) prefix(0xAA,) suffix(,0xBB)
};
unsigned char e[] = {
#embed "empty.bin" if_empty(0xFF)
};
