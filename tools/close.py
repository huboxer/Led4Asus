"""Asks a window to close, like its X button does. Usage: close.py WINDOW_ID"""
import sys
from ctypes import *
X=CDLL("libX11.so.6"); X.XOpenDisplay.restype=c_void_p; X.XInternAtom.restype=c_ulong
X.XInternAtom.argtypes=[c_void_p,c_char_p,c_int]
class M(Structure): _fields_=[("type",c_int),("serial",c_ulong),("send",c_int),("d",c_void_p),("w",c_ulong),("mt",c_ulong),("fmt",c_int),("l",c_long*5),("pad",c_long*12)]
d=X.XOpenDisplay(None); w=int(sys.argv[1])
m=M(type=33,d=d,w=w,mt=X.XInternAtom(d,b"WM_PROTOCOLS",0),fmt=32); m.l[0]=X.XInternAtom(d,b"WM_DELETE_WINDOW",0)
X.XSendEvent.argtypes=[c_void_p,c_ulong,c_int,c_long,c_void_p]; X.XSendEvent(d,w,0,0,byref(m)); X.XFlush.argtypes=[c_void_p]; X.XFlush(d)
