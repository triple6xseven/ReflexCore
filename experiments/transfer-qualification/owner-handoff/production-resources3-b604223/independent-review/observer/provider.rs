use std::{cell::RefCell,ffi::c_void};
type Hwnd=*mut c_void;
#[derive(Clone,Debug)]pub struct W {pub title:Vec<u16>, pub len:i32,pub visible:bool,pub cloaked:u32,pub dwm_ok:bool,pub text_ok:bool,pub rect:Option<[i32;4]>,pub pid:u32,pub stale:bool}
#[derive(Default)]struct State{ windows:Vec<W>, foreground:usize, enum_ok:bool, tracing:bool, trace:Vec<(u8,usize,i32)> }
thread_local!{static S:RefCell<State>=RefCell::new(State::default());}
pub fn configure(windows:Vec<W>,foreground:usize,enum_ok:bool,tracing:bool){S.with(|s|*s.borrow_mut()=State{trace:Vec::with_capacity(windows.len()*10+8),windows,foreground,enum_ok,tracing})}
pub fn clear_trace(){S.with(|s|s.borrow_mut().trace.clear())}
pub fn trace()->Vec<(u8,usize,i32)>{S.with(|s|s.borrow().trace.clone())}
fn read<R>(code:u8, hwnd:Hwnd, arg:i32, f:impl FnOnce(&W)->R)->R{S.with(|s|{let mut s=s.borrow_mut();let i=hwnd as usize; if s.tracing{s.trace.push((code,i,arg))};f(&s.windows[i-1])})}
fn event(code:u8,arg:i32){S.with(|s|{let mut s=s.borrow_mut();if s.tracing{s.trace.push((code,0,arg))}})}
pub unsafe fn GetForegroundWindow()->Hwnd{event(1,0);S.with(|s|s.borrow().foreground as Hwnd)}
pub unsafe fn EnumWindows(cb:Option<unsafe extern "system" fn(Hwnd,isize)->i32>,param:isize)->i32{event(2,0);let(n,ok)=S.with(|s|{let s=s.borrow();(s.windows.len(),s.enum_ok)});for i in 1..=n{if cb.unwrap()(i as Hwnd,param)==0{return 0}}ok as i32}
pub unsafe fn IsWindowVisible(h:Hwnd)->i32{read(3,h,0,|w|w.visible as i32)}
pub unsafe fn DwmGetWindowAttribute(h:Hwnd,a:u32,v:*mut u32,len:u32)->i32 {assert_eq!((a,len),(14,4));read(4,h,0,|w|{if w.dwm_ok{unsafe{*v=w.cloaked};0}else{-1}})}
pub unsafe fn GetWindowTextLengthW(h:Hwnd)->i32 {read(5,h,0,|w|w.len)}
pub unsafe fn GetWindowTextW(h:Hwnd,dst:*mut u16,max:i32)->i32{read(6,h,max,|w|{if !w.text_ok{return 0}; assert!((1..=4097).contains(&max)); let n=w.title.len().min(max as usize-1);let copy=if w.stale{n/2}else{n}; unsafe{std::ptr::copy_nonoverlapping(w.title.as_ptr(),dst,copy);*dst.add(n)=0;}n as i32})}
pub unsafe fn GetWindowThreadProcessId(h:Hwnd,pid:*mut u32)->u32{read(7,h,0,|w|{unsafe{*pid=w.pid};w.pid})}
pub unsafe fn GetWindowRect<T>(h:Hwnd,r:*mut T)->i32 {read(8,h,0,|w|{if let Some(rect)=w.rect{unsafe{*(r as *mut [i32;4])=rect};1}else{0}})}
